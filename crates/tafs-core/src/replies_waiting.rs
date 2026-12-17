//! A run of the person's own paused on its taf's question (`replies_waiting`; kiff/tafs
//! `docs/api.md`, "A taf's question"), as Android's `ReplyWaiting`: the taf, the run, the chat the
//! question waits in, and tafs cloud's words. Open opens the taf on Chat, where the question is and
//! a reply goes to it. The app decides nothing about them: tafs cloud lists them, and every word is
//! its.

use std::collections::HashSet;

use serde_json::Value;

use crate::browser_ways::shown;

/// A waiting question's words, both tafs cloud's: the line that names it, and the button's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyWaitingWords {
    pub line: String,
    pub open: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyWaiting {
    /// The taf, by tafs cloud's id.
    pub taf: String,
    pub taf_name: Option<String>,
    pub run: String,
    /// The chat the question waits in.
    pub session: String,
    /// The taf's own words, as asked.
    pub question: String,
    /// Its choices' labels; none for a question answered in words.
    pub choices: Vec<String>,
    pub words: ReplyWaitingWords,
    /// The taf's row on this computer (`Home`'s key), once Needs you finds it: Open goes there.
    pub key: Option<String>,
}

/// Home's `replies_waiting`, each read on its own, as Android's `EachReplyWaiting`: one with no taf,
/// run, chat, or either of its words is left out, never the rest, and so is a second for the same
/// run. A list that doesn't read is none.
pub fn read_list(items: &Value) -> Vec<ReplyWaiting> {
    let mut seen = HashSet::new();
    items
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(item)
                .filter(|r| seen.insert(r.run.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn filled(v: &Value, key: &str) -> Option<String> {
    v.get(key)?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().and_then(shown)
}

fn item(i: &Value) -> Option<ReplyWaiting> {
    let taf = i.get("taf").filter(|t| t.is_object())?;
    let w = i.get("words").filter(|w| w.is_object())?;
    Some(ReplyWaiting {
        taf: filled(taf, "id")?,
        taf_name: text(taf, "name"),
        run: filled(i, "run")?,
        session: filled(i, "session")?,
        question: text(i, "question").unwrap_or_default(),
        choices: i
            .get("choices")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|c| c.as_str().and_then(shown))
                    .collect()
            })
            .unwrap_or_default(),
        words: ReplyWaitingWords {
            line: text(w, "line")?,
            open: text(w, "open")?,
        },
        key: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(run: &str, session: &str, line: &str, open: &str, taf: &str) -> Value {
        json!({"taf": {"id": taf, "name": "Refunds"}, "run": run, "session": session, "card": "q1",
            "question": "Which shop?", "choices": ["Decathlon", "Fnac"], "since": "2026-12-09T09:00:00Z",
            "until": "2026-12-10T09:00:00Z", "words": {"line": line, "open": open}})
    }

    fn good(run: &str) -> Value {
        row(
            run,
            "sess_1",
            "Refunds asks: \"Which shop?\" (9 Dec)",
            "Open",
            "taf-aaaa",
        )
    }

    #[test]
    fn home_lists_a_taf_s_question_in_tafs_cloud_s_words() {
        let r = read_list(&json!([good("run_1")]));
        assert_eq!(r.len(), 1);
        let q = &r[0];
        assert_eq!(
            (
                q.taf.as_str(),
                q.taf_name.as_deref(),
                q.run.as_str(),
                q.session.as_str(),
                q.question.as_str()
            ),
            (
                "taf-aaaa",
                Some("Refunds"),
                "run_1",
                "sess_1",
                "Which shop?"
            )
        );
        assert_eq!(q.choices, vec!["Decathlon", "Fnac"]);
        assert_eq!(q.words.line, "Refunds asks: \"Which shop?\" (9 Dec)");
        assert_eq!(q.words.open, "Open");
    }

    #[test]
    fn a_row_it_can_t_open_is_left_out_and_a_run_is_listed_once() {
        let list = json!([
            good("run_1"),
            row("run_2", "", "line", "Open", "taf-aaaa"),
            row("run_3", "sess", "", "Open", "taf-aaaa"),
            row("run_4", "sess", "line", " ", "taf-aaaa"),
            row("", "sess", "line", "Open", "taf-aaaa"),
            row("run_5", "sess", "line", "Open", ""),
            {},
            7,
            row(
                "run_1",
                "sess_1",
                "a second row for run_1",
                "Open",
                "taf-aaaa"
            ),
        ]);
        let runs: Vec<String> = read_list(&list).into_iter().map(|r| r.run).collect();
        assert_eq!(runs, vec!["run_1"]);
    }

    #[test]
    fn none_or_a_list_that_doesn_t_read_is_none() {
        assert!(read_list(&json!([])).is_empty());
        assert!(read_list(&json!({})).is_empty());
        assert!(read_list(&Value::Null).is_empty());
    }
}
