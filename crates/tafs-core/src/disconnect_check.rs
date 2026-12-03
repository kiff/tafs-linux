//! Disconnect on a connection nothing uses (a taf's setup, `unused`): before the signed
//! Disconnect, tafs cloud checks again, at the owner's tap, that no version uses the connection
//! and nothing waits on it (`POST /v1/tafs/{id}/connections/{grant}/disconnect-check`, as the
//! session with planque's grants proof). It disconnects nothing itself. Only a 2xx goes on to the
//! Disconnect; a 409 (`in_use`) says tafs cloud's words and Setup is read again; anything else
//! says the app's line for its status. Nothing is disconnected on either.

use serde_json::Value;

use crate::access::path_part;
use crate::browser_ways::shown;
use crate::words::{WordBook, WordsError};

/// The check's path, its parts escaped; none when the taf's id or the connection is empty, "."
/// or "..", and then nothing is sent.
pub fn path(taf: &str, grant: &str) -> Option<String> {
    Some(format!(
        "/v1/tafs/{}/connections/{}/disconnect-check",
        path_part(taf)?,
        path_part(grant)?
    ))
}

/// What tafs cloud's answer to the check means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
    /// Still unused (2xx): on to the Disconnect, with its security-key approval.
    Unused,
    /// In use now (409): tafs cloud's words when it sent them, and Setup is read again.
    InUse(Option<String>),
    /// Any other status, or no answer (0): the app's line for it.
    Refused(u16),
}

impl Checked {
    /// The answer's status and body, or none when it didn't reach tafs cloud, for `grant`, the
    /// connection asked about. A 2xx goes on only when its body says `unused: true` for that same
    /// grant: any other 2xx reads as refused, so nothing is disconnected on an answer that doesn't
    /// say so.
    pub fn read(answer: Option<(u16, &[u8])>, grant: &str) -> Checked {
        match answer {
            None => Checked::Refused(0),
            Some((status @ 200..=299, body)) => {
                let v = serde_json::from_slice::<Value>(body).ok();
                let says = v.as_ref().is_some_and(|v| {
                    v.get("unused") == Some(&Value::Bool(true))
                        && v.get("grant").and_then(Value::as_str) == Some(grant)
                });
                if says {
                    Checked::Unused
                } else {
                    Checked::Refused(status)
                }
            }
            Some((409, body)) => Checked::InUse(
                serde_json::from_slice::<Value>(body)
                    .ok()
                    .as_ref()
                    .and_then(|v| v.get("words"))
                    .and_then(Value::as_str)
                    .and_then(shown),
            ),
            Some((status, _)) => Checked::Refused(status),
        }
    }

    /// Whether the Disconnect goes on.
    pub fn goes_on(&self) -> bool {
        matches!(self, Checked::Unused)
    }

    /// Whether Setup is read again: in use now, so the offer may be gone.
    pub fn reads_again(&self) -> bool {
        matches!(self, Checked::InUse(_))
    }

    /// What the sheet says when it doesn't go on: tafs cloud's words, else the word book's line
    /// for the status (changed for a 409, down for a 5xx, offline with no answer). None when it
    /// goes on.
    pub fn words(&self, w: &WordBook) -> Option<Result<String, WordsError>> {
        match self {
            Checked::Unused => None,
            Checked::InUse(Some(words)) => Some(Ok(words.clone())),
            Checked::InUse(None) => Some(crate::signin::plain_words(w, 409)),
            Checked::Refused(status) => Some(crate::signin::plain_words(w, *status)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::escaped;
    use serde_json::json;

    fn contract(name: &str) -> Value {
        let path = format!(
            "{}/../../shared/contracts/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap()
    }

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    /// The `POST` a contract's `about` names, its `{…}` filled with `parts` in order.
    fn route(about: &str, parts: &[&str]) -> String {
        let path = about
            .strip_prefix("POST ")
            .and_then(|a| a.split([',', ' ']).next())
            .unwrap();
        let mut out = String::new();
        let mut parts = parts.iter();
        for piece in path.split('/').skip(1) {
            out.push('/');
            if piece.starts_with('{') && piece.ends_with('}') {
                out.push_str(&escaped(parts.next().unwrap()));
            } else {
                out.push_str(piece);
            }
        }
        assert!(parts.next().is_none());
        out
    }

    fn body(v: &Value) -> Vec<u8> {
        serde_json::to_vec(v).unwrap()
    }

    #[test]
    fn the_check_goes_where_tafs_cloud_says_for_the_connection_setup_offers() {
        let unused = contract("disconnect-check");
        let in_use = contract("disconnect-check-in-use");
        let about = unused["about"].as_str().unwrap();
        assert!(about.starts_with("POST /v1/tafs/{id}/connections/{grant}/disconnect-check"));
        assert!(in_use["about"]
            .as_str()
            .unwrap()
            .starts_with("POST /v1/tafs/{id}/connections/{grant}/disconnect-check"));
        // The connection Setup offers to disconnect is the one tafs cloud checked.
        let setup = contract("taf-setup-unused");
        let offered = setup["answer"]["connections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["unused"].is_object())
            .unwrap();
        let grant = offered["id"].as_str().unwrap();
        assert_eq!(unused["answer"]["grant"].as_str(), Some(grant));
        let taf = "taf-aaaa0000000000000000";
        assert_eq!(path(taf, grant), Some(route(about, &[taf, grant])));
        assert_eq!(
            path(taf, grant).as_deref(),
            Some("/v1/tafs/taf-aaaa0000000000000000/connections/g_old/disconnect-check")
        );
        // Each part escaped, "/" and " " included.
        assert_eq!(
            path("taf 1", "g/1?x").as_deref(),
            Some("/v1/tafs/taf%201/connections/g%2F1%3Fx/disconnect-check")
        );
        // A check is never one the device signs: it goes as the session with the proof.
        let p = path(taf, grant).unwrap();
        assert!(!crate::signed::signed("POST", &p));
        assert!(!crate::signed::signed_at_cloud("POST", &p));
    }

    #[test]
    fn a_part_that_is_empty_or_only_dots_makes_no_check() {
        for bad in ["", ".", ".."] {
            assert_eq!(path(bad, "g_old"), None, "{bad:?}");
            assert_eq!(path("taf-1", bad), None, "{bad:?}");
        }
        assert!(path("...", "..g").is_some());
    }

    #[test]
    fn still_unused_goes_on_to_the_disconnect() {
        let unused = contract("disconnect-check");
        assert_eq!(unused["answer"]["unused"], json!(true));
        let grant = unused["answer"]["grant"].as_str().unwrap();
        let c = Checked::read(Some((200, &body(&unused["answer"]))), grant);
        assert_eq!(c, Checked::Unused);
        assert!(c.goes_on() && !c.reads_again());
        assert_eq!(c.words(&en()), None);
        // A 2xx that doesn't say unused for this grant goes nowhere.
        for b in [
            b"".to_vec(),
            b"not json".to_vec(),
            body(&json!({"grant": grant})),
            body(&json!({"unused": false, "grant": grant})),
            body(&json!({"unused": "true", "grant": grant})),
            body(&json!({"unused": true})),
            body(&json!({"unused": true, "grant": "g_other"})),
        ] {
            let c = Checked::read(Some((200, &b)), grant);
            assert_eq!(c, Checked::Refused(200));
            assert!(!c.goes_on() && !c.reads_again());
        }
        assert_eq!(
            Checked::read(Some((204, b"")), grant),
            Checked::Refused(204)
        );
    }

    #[test]
    fn in_use_says_tafs_clouds_words_and_reads_setup_again() {
        let in_use = contract("disconnect-check-in-use");
        assert_eq!(in_use["answer"]["code"], json!("in_use"));
        let c = Checked::read(Some((409, &body(&in_use["answer"]))), "g_old");
        let sent = in_use["answer"]["words"].as_str().unwrap();
        assert_eq!(c, Checked::InUse(Some(sent.to_string())));
        assert!(!c.goes_on() && c.reads_again());
        assert_eq!(c.words(&en()).unwrap().unwrap(), sent);
        assert_eq!(
            sent,
            "It's in use now, so it wasn't disconnected. Open the taf's setup again."
        );
    }

    #[test]
    fn in_use_without_words_says_the_word_books_changed_line() {
        let w = en();
        let changed = crate::signin::plain_words(&w, 409).unwrap();
        for b in [
            json!({"error": "in use", "code": "in_use"}),
            json!({"code": "in_use", "words": "  "}),
            json!({"code": "in_use", "words": "\u{202E}\u{2066}"}),
            json!({"code": "in_use", "words": 3}),
            json!("in_use"),
        ] {
            let c = Checked::read(Some((409, &body(&b))), "g_old");
            assert_eq!(c, Checked::InUse(None), "{b}");
            assert!(!c.goes_on() && c.reads_again());
            assert_eq!(c.words(&w).unwrap().unwrap(), changed);
        }
        let c = Checked::read(Some((409, b"not json")), "g_old");
        assert_eq!(c, Checked::InUse(None));
        // Direction marks are taken out of tafs cloud's words.
        let c = Checked::read(
            Some((409, &body(&json!({"words": "In\u{202E} use"})))),
            "g_old",
        );
        assert_eq!(c, Checked::InUse(Some("In use".to_string())));
    }

    #[test]
    fn any_other_answer_says_the_apps_line_and_disconnects_nothing() {
        let w = en();
        let words = |key: &str| w.line(key).unwrap();
        for (answer, status, key) in [
            (Some(401u16), 401u16, "error.youre_signed_out"),
            (Some(500), 500, "error.down"),
            (Some(403), 403, "error.not_allowed"),
            (Some(404), 404, "error.ours"),
            (None, 0, "error.offline"),
        ] {
            // tafs cloud's words on any other status are never said.
            let b = body(&json!({"words": "Disconnected.", "unused": true}));
            let c = Checked::read(answer.map(|s| (s, b.as_slice())), "g_old");
            assert_eq!(c, Checked::Refused(status));
            assert!(!c.goes_on() && !c.reads_again());
            assert_eq!(c.words(&w).unwrap().unwrap(), words(key));
        }
    }
}
