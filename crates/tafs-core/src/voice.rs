//! Talking to a taf: consent A as tafs cloud serves it (`GET /v1/me/voice`, tafs `docs/voice.md`),
//! drawn only whole, and the yes that names exactly the words drawn (`POST /v1/me/voice/consent`).
//! The words are never the app's own: tafs cloud's, in the app's language, with their SHA-256,
//! which the app checks is the hash of exactly what it draws, hashed as tafs cloud does.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::coach::{field, object, text, Read};

/// `GET /v1/me/voice`: whether calls are on for the account, the person's consent, the words in force.
pub const ME_VOICE: &str = "/v1/me/voice";
/// `POST` a yes, `DELETE` to withdraw it (which ends an open call at once).
pub const CONSENT: &str = "/v1/me/voice/consent";

/// Consent A's words in the app's language, as served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentWords {
    pub lang: String,
    pub version: String,
    pub title: String,
    pub body: String,
    pub allow: String,
    pub not_now: String,
    pub sha256: String,
}

impl ConsentWords {
    fn read(v: &Value) -> Read<ConsentWords> {
        let r = object(v)?;
        Ok(ConsentWords {
            lang: text(r, "lang")?,
            version: text(r, "version")?,
            title: text(r, "title")?,
            body: text(r, "body")?,
            allow: text(r, "allow")?,
            not_now: text(r, "not_now")?,
            sha256: text(r, "sha256")?,
        })
    }

    /// The hash of exactly these words, as tafs cloud makes it (`voiceConsentWords`).
    pub fn hash(&self) -> String {
        let all = format!(
            "{}\n{}\n[{}] [{}]\n",
            self.title, self.body, self.allow, self.not_now
        );
        Sha256::digest(all.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Drawn only whole: every part there, and the served hash the hash of exactly these words.
    pub fn drawable(&self) -> bool {
        [
            &self.version,
            &self.title,
            &self.body,
            &self.allow,
            &self.not_now,
        ]
        .iter()
        .all(|s| !s.trim().is_empty())
            && self.sha256 == self.hash()
    }

    /// The yes: the version and hash of the words on the screen, never others.
    pub fn yes(&self) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({"version": self.version, "sha256": self.sha256}))
            .unwrap_or_default()
    }
}

/// The account's voice, as `GET /v1/me/voice` (and a yes's answer) says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceAccount {
    /// Calls may start for the account.
    pub on: bool,
    /// The version the person said yes to, while that yes stands.
    pub consent: Option<String>,
    pub version_in_force: String,
    /// The words in force, where they can be drawn whole; none otherwise.
    pub words: Option<ConsentWords>,
}

/// What a tap on Talk does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tap {
    /// Consent A first: Allow sends its yes, then the call starts.
    Consent(ConsentWords),
    /// The yes stands: the call starts.
    Start,
    /// Nothing can start here now: Talk isn't drawn.
    Nothing,
}

impl VoiceAccount {
    /// Strictly: `on`, `consent` (null or its version) and `version_in_force`; the words leniently.
    pub fn read(body: &[u8]) -> Option<VoiceAccount> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Self::read_value(&v).ok()
    }

    fn read_value(v: &Value) -> Read<VoiceAccount> {
        let r = object(v)?;
        let on = match field(r, "on") {
            Some(Value::Bool(b)) => *b,
            _ => return Err(()),
        };
        let consent = match r.get("consent") {
            None | Some(Value::Null) => None,
            Some(c) => Some(text(object(c)?, "version")?),
        };
        let words = field(r, "words")
            .and_then(|w| ConsentWords::read(w).ok())
            .filter(ConsentWords::drawable);
        Ok(VoiceAccount {
            on,
            consent,
            version_in_force: text(r, "version_in_force")?,
            words,
        })
    }

    /// The person's yes is to the version in force.
    pub fn consented(&self) -> bool {
        self.consent.as_deref() == Some(self.version_in_force.as_str())
    }

    /// What a tap does: start where the yes stands, consent A where it can be drawn whole and is
    /// the version in force, nothing otherwise (calls off, or words that can't be drawn).
    pub fn tap(&self) -> Tap {
        if !self.on {
            Tap::Nothing
        } else if self.consented() {
            Tap::Start
        } else {
            match &self.words {
                Some(w) if w.version == self.version_in_force => Tap::Consent(w.clone()),
                _ => Tap::Nothing,
            }
        }
    }
}

/// Talk is drawn where tafs cloud's per-taf flag says available and the account can call or be
/// asked: a tap always does something.
pub fn talkable(available: bool, account: Option<&VoiceAccount>) -> bool {
    available && account.is_some_and(|a| a.tap() != Tap::Nothing)
}

/// A yes refused with 409 `consent_changed`: the words now in force, where its answer carries
/// them drawable, to be shown again.
pub fn consent_changed(body: &[u8]) -> Option<ConsentWords> {
    let v: Value = serde_json::from_slice(body).ok()?;
    if v.get("code").and_then(Value::as_str) != Some("consent_changed") {
        return None;
    }
    ConsentWords::read(v.get("words")?)
        .ok()
        .filter(ConsentWords::drawable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract() -> Value {
        let path = format!(
            "{}/../../shared/contracts/voice-call.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["answer"].clone()
    }

    fn account(v: &Value) -> Option<VoiceAccount> {
        VoiceAccount::read(&serde_json::to_vec(v).unwrap())
    }

    #[test]
    fn the_contracts_words_hash_as_tafs_cloud_hashes_them() {
        let a = contract();
        let read = account(&a["consent_read"]).unwrap();
        let words = read.words.clone().expect("drawable");
        assert_eq!(words.hash(), a["consent_read"]["words"]["sha256"]);
        assert!(read.on && read.consent.is_none() && !read.consented());
        assert_eq!(read.tap(), Tap::Consent(words.clone()));
        let yes: Value = serde_json::from_slice(&words.yes()).unwrap();
        assert_eq!(
            yes,
            serde_json::json!({"version": words.version, "sha256": words.sha256})
        );
        let given = account(&a["consent_given"]).unwrap();
        assert!(given.consented());
        assert_eq!(given.tap(), Tap::Start);
        assert!(talkable(true, Some(&read)) && talkable(true, Some(&given)));
        assert!(!talkable(false, Some(&given)));
        assert!(!talkable(true, None));
    }

    #[test]
    fn words_are_drawn_only_whole() {
        let a = contract();
        // One character changed anywhere, or a part missing or blank: not drawn, and no tap.
        for (key, to) in [
            ("title", Value::from("Talk to your taf")),
            ("body", Value::from("Your voice stays here.")),
            ("allow", Value::from("Allow")),
            ("not_now", Value::from("")),
            ("sha256", Value::from("0".repeat(64))),
            ("allow", Value::Null),
        ] {
            let mut v = a["consent_read"].clone();
            v["words"][key] = to;
            let read = account(&v).expect("the read stands without its words");
            assert_eq!(read.words, None, "{key}");
            assert_eq!(read.tap(), Tap::Nothing, "{key}");
            assert!(!talkable(true, Some(&read)));
        }
        // A yes that stands needs no words.
        let mut v = a["consent_given"].clone();
        v["words"] = Value::Null;
        assert_eq!(account(&v).unwrap().tap(), Tap::Start);
    }

    #[test]
    fn calls_off_or_an_old_yes_never_start() {
        let a = contract();
        let mut off = a["consent_given"].clone();
        off["on"] = Value::Bool(false);
        assert_eq!(account(&off).unwrap().tap(), Tap::Nothing);
        // A yes to an earlier version asks again, with the words in force.
        let mut old = a["consent_given"].clone();
        old["consent"]["version"] = Value::from("2026-12-05.2");
        let old = account(&old).unwrap();
        assert!(!old.consented());
        assert!(matches!(old.tap(), Tap::Consent(_)));
        // Words of another version than the one in force are never asked.
        let mut other = a["consent_read"].clone();
        other["version_in_force"] = Value::from("2026-12-07");
        assert_eq!(account(&other).unwrap().tap(), Tap::Nothing);
    }

    #[test]
    fn the_read_is_strict_where_it_decides() {
        let a = contract();
        for (key, to) in [
            ("on", Value::from("true")),
            ("on", Value::Null),
            ("version_in_force", Value::Null),
            ("consent", Value::from("2026-12-06")),
        ] {
            let mut v = a["consent_given"].clone();
            v[key] = to;
            assert_eq!(account(&v), None, "{key}");
        }
        assert_eq!(VoiceAccount::read(b"[]"), None);
    }

    #[test]
    fn a_changed_consent_shows_the_words_in_force() {
        let a = contract();
        let words = a["consent_read"]["words"].clone();
        let body = serde_json::json!({"code": "consent_changed", "message": "read them again", "words": words});
        let shown = consent_changed(&serde_json::to_vec(&body).unwrap()).unwrap();
        assert!(shown.drawable());
        assert_eq!(consent_changed(br#"{"code":"consent_changed"}"#), None);
        let other = serde_json::json!({"code": "consent_a", "words": words});
        assert_eq!(consent_changed(&serde_json::to_vec(&other).unwrap()), None);
    }
}
