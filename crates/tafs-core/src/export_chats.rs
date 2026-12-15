//! Export my chats (`ExportChatsView.swift`, `TafsCloud.exportChats` and `splitExport`,
//! `AppModel.exportChats`; kiff/tafs#424): the person's own chats, trials and notes, for their
//! rights of access and portability, from `GET /v1/me/chats/export`, as two files:
//! `tafs-chats.json` and `tafs-chats.txt`.

use serde_json::Value;

use crate::words::{WordBook, WordsError};

pub const PATH: &str = "/v1/me/chats/export";
pub const JSON_FILE: &str = "tafs-chats.json";
pub const TEXT_FILE: &str = "tafs-chats.txt";

/// The two files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    /// The answer without `readable`, its keys sorted, pretty-printed.
    pub json: Vec<u8>,
    /// `readable`, the same as text; empty when tafs cloud sent none.
    pub text: String,
}

/// `splitExport`: tafs cloud's answer split into its two files; none when it isn't an object.
pub fn split(body: &[u8]) -> Option<Files> {
    let Value::Object(mut o) = serde_json::from_slice::<Value>(body).ok()? else {
        return None;
    };
    let text = match o.remove("readable") {
        Some(Value::String(s)) => s,
        _ => String::new(),
    };
    // serde_json's map keeps its keys sorted, as `.sortedKeys`; slashes are never escaped.
    let json = serde_json::to_vec_pretty(&Value::Object(o)).ok()?;
    Some(Files { json, text })
}

/// The section's words (`ExportChatsSection`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    pub row: String,
    pub try_again: String,
    pub preparing: String,
    pub footer: String,
}

pub fn lines(w: &WordBook) -> Result<Lines, WordsError> {
    Ok(Lines {
        row: w.line("export.row")?,
        try_again: w.line("common.try_again")?,
        preparing: w.line("export.preparing")?,
        footer: w.line("export.own_chats_each_taf_coach")?,
    })
}

/// "Ready: {files}. Share again", naming the two files.
pub fn ready(w: &WordBook) -> Result<String, WordsError> {
    w.get(
        "export.ready_share_again",
        &[("files", &format!("{JSON_FILE}, {TEXT_FILE}"))],
    )
}

/// Why it wasn't exported when no answer came: check the connection.
pub fn not_read(w: &WordBook) -> Result<String, WordsError> {
    w.line("connect.chats_were_not_exported_check")
}

/// A refusal's own words (`TafsCloud.refusal`): tafs cloud's `words`, in the person's language,
/// trimmed, from an answer that isn't a 2xx; none when it sent none, or blank, or another shape.
/// The English `error` beside them is never shown.
pub fn refused_words(status: u16, body: &[u8]) -> Option<String> {
    if (200..300).contains(&status) {
        return None;
    }
    let v: Value = serde_json::from_slice(body).ok()?;
    let words = v.get("words")?.as_str()?.trim();
    (!words.is_empty()).then(|| words.to_string())
}

/// What the read brought back (`exportChats`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read<'a> {
    /// tafs cloud wasn't reached, or the answer stopped on the way.
    NotReached,
    /// An answer came that this app can't take (too big, say).
    Unreadable,
    /// tafs cloud's answer: its status and body.
    Answer(u16, &'a [u8]),
}

/// The export split into its two files, or why not, as Android's `ErrorWords.of` and the Mac's
/// `ChatsExport.why` say it: tafs cloud's `words` as they come (the export's cap, 503
/// `export_too_many_chats`); a refusal with none says what its status means after "Your chats
/// weren't exported." (`signin::plain_words`: a 5xx is on our side, a 401 a sign-in), never its
/// English `error`; an answer that isn't an export is ours; and "check your connection" only when
/// no answer came.
pub fn files_or_why(w: &WordBook, read: Read) -> Result<Files, String> {
    let not_exported = |why: Result<String, WordsError>| {
        w.get("export.not_exported", &[("why", &why.unwrap_or_default())])
            .unwrap_or_default()
    };
    let ours = || not_exported(w.line("error.ours"));
    match read {
        Read::NotReached => Err(not_read(w).unwrap_or_default()),
        Read::Unreadable => Err(ours()),
        Read::Answer(status, body) if !(200..300).contains(&status) => {
            Err(refused_words(status, body)
                .unwrap_or_else(|| not_exported(crate::signin::plain_words(w, status))))
        }
        Read::Answer(_, body) => split(body).ok_or_else(ours),
    }
}

pub fn not_saved(w: &WordBook) -> Result<String, WordsError> {
    let device = w.line("device.linux")?;
    w.get("chat.chats_were_not_exported_could", &[("device", &device)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_export_is_split_into_its_two_files() {
        let body = br#"{"readable":"Chats in tafs\nRae: no chats","tafs":[{"id":"t/1","name":"Rae","chats":[],"notes":[]}],"person":"p","exported_at":"2026-11-16T03:00:00Z","account":"a"}"#;
        let f = split(body).unwrap();
        assert_eq!(f.text, "Chats in tafs\nRae: no chats");
        let s = String::from_utf8(f.json.clone()).unwrap();
        assert!(!s.contains("readable"));
        // Sorted keys, pretty-printed, slashes as they are.
        let keys: Vec<usize> = ["\"account\"", "\"exported_at\"", "\"person\"", "\"tafs\""]
            .iter()
            .map(|k| s.find(k).unwrap())
            .collect();
        assert!(keys.windows(2).all(|p| p[0] < p[1]), "{s}");
        assert!(s.contains("\"t/1\""));
        assert!(s.contains("\n  "));
        let back: Value = serde_json::from_slice(&f.json).unwrap();
        assert_eq!(back["tafs"][0]["name"], "Rae");
        // No readable: an empty text file.
        assert_eq!(split(br#"{"tafs":[]}"#).unwrap().text, "");
        // Not an object: not what tafs cloud sends.
        assert_eq!(split(b"[]"), None);
        assert_eq!(split(b"nope"), None);
    }

    #[test]
    fn the_words_read_in_every_language() {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert_eq!(
            ready(&en).unwrap(),
            "Ready: tafs-chats.json, tafs-chats.txt. Share again"
        );
        assert_eq!(lines(&en).unwrap().row, "Export my chats");
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            lines(&w).unwrap();
            ready(&w).unwrap();
            not_read(&w).unwrap();
            not_saved(&w).unwrap();
        }
    }

    #[test]
    fn a_refusal_says_tafs_clouds_words_never_its_english_error() {
        let cap = br#"{"error":"export_too_many_chats","message":"Too many chats","words":"  Trop de chats pour un seul export.  "}"#;
        assert_eq!(
            refused_words(503, cap).as_deref(),
            Some("Trop de chats pour un seul export.")
        );
        // Any refusal with words says them, as the iPad's `TafsCloud.refusal`.
        assert_eq!(
            refused_words(409, br#"{"words":"Halted"}"#).as_deref(),
            Some("Halted")
        );
        // No words, blank words, another shape, or not JSON: the app's own line.
        for body in [
            &br#"{"error":"export_too_many_chats"}"#[..],
            br#"{"words":"   "}"#,
            br#"{"words":{"line":"x"}}"#,
            br#"["words"]"#,
            b"<html>",
        ] {
            assert_eq!(refused_words(503, body), None);
        }
        // A 2xx is never a refusal, whatever it carries.
        assert_eq!(refused_words(200, br#"{"words":"Done"}"#), None);
    }

    fn why(read: Read) -> String {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        files_or_why(&en, read).unwrap_err()
    }

    /// A refusal without tafs cloud's words says what its status means after "Your chats weren't
    /// exported.", as Android's `ErrorWords.of` and the Mac's `ChatsExport.why` say it: never
    /// "check your connection", since tafs cloud answered, and never its English `error`.
    #[test]
    fn a_refusal_without_words_says_what_its_status_means() {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let body = br#"{"error":"refused for the code, in English"}"#;
        for (status, means) in [
            (
                500,
                "It isn't working on our side right now. Try again later.".to_string(),
            ),
            (
                502,
                "It isn't working on our side right now. Try again later.".to_string(),
            ),
            (
                503,
                "It isn't working on our side right now. Try again later.".to_string(),
            ),
            (401, "You're signed out. Sign in again.".to_string()),
            (403, en.line("error.not_allowed").unwrap()),
            (429, en.line("error.busy").unwrap()),
            (404, en.line("error.ours").unwrap()),
        ] {
            let said = why(Read::Answer(status, body));
            assert_eq!(
                said,
                format!("Your chats weren't exported. {means}"),
                "{status}"
            );
            assert!(!said.contains("refused for the code"), "{status}");
        }
        // Blank words, or a body that isn't JSON: the status still says it.
        assert_eq!(
            why(Read::Answer(503, br#"{"words":"  "}"#)),
            "Your chats weren't exported. It isn't working on our side right now. Try again later."
        );
        assert_eq!(
            why(Read::Answer(401, b"<html>")),
            "Your chats weren't exported. You're signed out. Sign in again."
        );
        // tafs cloud's words, as for the export's cap, show as they come.
        let cap = br#"{"error":"x","code":"export_too_many_chats","words":"Trop de chats."}"#;
        assert_eq!(why(Read::Answer(503, cap)), "Trop de chats.");
    }

    /// "Check your connection" only when no answer came; one that came but isn't an export, or
    /// can't be taken, is on our side, as the Mac says it.
    #[test]
    fn only_a_read_that_never_came_says_to_check_the_connection() {
        let ours = "Your chats weren't exported. This app and the server didn't understand each other. We're on it.";
        assert_eq!(
            why(Read::NotReached),
            "Your chats weren't exported. Check your connection and try again."
        );
        assert_eq!(why(Read::Unreadable), ours);
        assert_eq!(why(Read::Answer(200, b"[]")), ours);
        assert_eq!(why(Read::Answer(200, b"nope")), ours);
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        // Any 2xx is the answer, not only a 200.
        for status in [200, 201, 204, 299] {
            let f =
                files_or_why(&en, Read::Answer(status, br#"{"readable":"hi","tafs":[]}"#)).unwrap();
            assert_eq!(f.text, "hi", "{status}");
        }
    }
}
