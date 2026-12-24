//! How to go on when an act needs a signature this computer can't give: KIFF says it with its refusal (`go_on`), from its one
//! table of routes, and the app keeps no list of its own. An answer with no such word, or with one this app doesn't know, is
//! an ordinary refusal and says what it said.

use serde_json::Value;

use crate::signin::Answer;
use crate::words::{WordBook, WordsError};

/// KIFF's word for how a refused act can still be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoOn {
    /// This computer signs it itself.
    Sign,
    /// This computer asks its person's phone.
    Ask,
    /// No phone of theirs approves yet: adding one is the way.
    AddPhone,
    /// A phone may be asked, and theirs doesn't draw this act yet.
    NotYet,
    /// It's never asked for from a computer: it's done on the phone.
    OnPhone,
}

impl GoOn {
    /// The word on a refusal: a `403` for want of a signature, or a `400` to an ask that can't be made. Anything else says
    /// nothing of how to go on.
    pub fn read(answer: &Answer) -> Option<GoOn> {
        if !matches!(answer.status, 400 | 403) {
            return None;
        }
        let fields: Value = serde_json::from_slice(&answer.body).ok()?;
        match fields.get("go_on")?.as_str()? {
            "sign" => Some(GoOn::Sign),
            "ask" => Some(GoOn::Ask),
            "add_phone" => Some(GoOn::AddPhone),
            "not_yet" => Some(GoOn::NotYet),
            "on_phone" => Some(GoOn::OnPhone),
            _ => None,
        }
    }

    /// What's said where the act has to be done on the phone, in `place`, the phone's own name for the screen. None where
    /// there's a button in its stead.
    pub fn line(self, w: &WordBook, place: &str) -> Result<Option<String>, WordsError> {
        let key = match self {
            GoOn::NotYet => "approval.go_on_not_yet",
            GoOn::OnPhone => "approval.go_on_on_phone",
            GoOn::Sign | GoOn::Ask | GoOn::AddPhone => return Ok(None),
        };
        w.get(key, &[("place", place)]).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(status: u16, body: &str) -> Option<GoOn> {
        GoOn::read(&Answer {
            status,
            body: body.as_bytes().to_vec(),
        })
    }

    /// Attack: a word this app doesn't know, one on another answer, or none, is taken for leave to sign or to ask.
    #[test]
    fn only_kiffs_own_word_on_a_refusal_says_how_to_go_on() {
        for (word, is) in [
            ("sign", GoOn::Sign),
            ("ask", GoOn::Ask),
            ("add_phone", GoOn::AddPhone),
            ("not_yet", GoOn::NotYet),
            ("on_phone", GoOn::OnPhone),
        ] {
            let body = format!(r#"{{"error":"signature_required","go_on":"{word}"}}"#);
            assert_eq!(refused(403, &body), Some(is), "{word}");
            assert_eq!(refused(400, &body), Some(is), "{word} to an ask");
            for status in [200, 401, 409, 503] {
                assert_eq!(refused(status, &body), None, "{word} on a {status}");
            }
        }
        for body in [
            r#"{"error":"view_only"}"#,
            r#"{"go_on":"Ask"}"#,
            r#"{"go_on":"later"}"#,
            r#"{"go_on":["ask"]}"#,
            r#"{"go_on":""}"#,
            "ask",
            "",
        ] {
            assert_eq!(refused(403, body), None, "{body}");
        }
    }
}
