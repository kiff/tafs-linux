//! Talking to a taf: consent A as tafs cloud serves it (`GET /v1/me/voice`, tafs `docs/voice.md`),
//! drawn only whole, and the yes that names exactly the words drawn (`POST /v1/me/voice/consent`).
//! The words are never the app's own: tafs cloud's, in the app's language, with their SHA-256,
//! which the app checks is the hash of exactly what it draws, hashed as tafs cloud does.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::coach::{field, int_if, object, text, text_if, Read};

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
        .all(|s| crate::held::has_words(s))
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

/// How long a call's start waits for tafs cloud, as the iPhone's: Talk waits while it's asked, and
/// a start sent over a line that dropped would otherwise hold it for the requests' 30 s.
pub const START_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

/// `POST /v1/tafs/{id}/voice/session`: a call's start, at tafs cloud's id for the taf.
pub fn session_path(taf: &str) -> String {
    format!("/v1/tafs/{}/voice/session", crate::work::segment(taf))
}

/// The start's body: the app's language, as the call is spoken in it, and this computer's IANA
/// zone, as the call says its dates and times in it (tafs cloud checks it, else the account's).
pub fn start_body(lang: &str, time_zone: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "lang": lang, "time_zone": time_zone }))
        .unwrap_or_default()
}

/// A call tafs cloud started: where the relay is, and the ticket and session the hello sends.
/// Neither the ticket nor the session is ever printed.
#[derive(Clone, PartialEq, Eq)]
pub struct VoiceStart {
    pub call: String,
    pub url: String,
    pub ticket: String,
    pub voice_session: String,
    pub max_seconds: i64,
    pub included_seconds_left: Option<i64>,
    pub credits_per_minute: Option<i64>,
    /// A call in the app's language may go badly: tafs cloud's sentence saying so, as written.
    pub language_line: Option<String>,
}

impl std::fmt::Debug for VoiceStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceStart")
            .field("call", &self.call)
            .field("url", &self.url)
            .field("max_seconds", &self.max_seconds)
            .finish_non_exhaustive()
    }
}

impl VoiceStart {
    /// Opened only on a `wss://` address with a ticket and a session.
    pub fn read(body: &[u8]) -> Option<VoiceStart> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let r = object(&v).ok()?;
        let start = VoiceStart {
            call: text(r, "call").ok()?,
            url: text(r, "url").ok()?,
            ticket: text(r, "ticket").ok()?,
            voice_session: text(r, "voice_session").ok()?,
            max_seconds: int_if(r, "max_seconds").ok()??,
            included_seconds_left: int_if(r, "included_seconds_left").ok().flatten(),
            credits_per_minute: int_if(r, "credits_per_minute").ok().flatten(),
            language_line: text_if(r, "language_line")
                .ok()
                .flatten()
                .filter(|l| !l.trim().is_empty()),
        };
        start.openable().then_some(start)
    }

    fn openable(&self) -> bool {
        self.url.starts_with("wss://")
            && self.url.len() > "wss://".len()
            && !self.ticket.trim().is_empty()
            && !self.voice_session.trim().is_empty()
            && self.max_seconds > 0
    }

    /// The minutes line under the line on where the voice goes: the plan's whole minutes left,
    /// rounded down, while one is left, else the credits a minute; none without either. The
    /// day's safety cap is never shown as minutes left.
    pub fn minutes_line(&self, w: &crate::words::WordBook) -> Option<String> {
        match (self.included_seconds_left, self.credits_per_minute) {
            (Some(s), _) if s >= 60 => w
                .get(
                    "voice.call.minutes_left",
                    &[("minutes", &(s / 60).to_string())],
                )
                .ok(),
            (_, Some(c)) => w
                .get("voice.call.uses_credits", &[("credits", &c.to_string())])
                .ok(),
            _ => None,
        }
    }
}

/// A start tafs cloud refused: its code, and its words for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Consent A first (403 `consent_a`): the words in force, where they can be drawn whole.
    Consent(Option<ConsentWords>),
    /// tafs cloud's own sentence (`line`), as written, else its message; the app keeps no line of
    /// its own for any code.
    Said(String),
}

/// A refused start's answer: `consent_a` asks again; any other says tafs cloud's words, or
/// the app's "Voice isn't available right now" where it gave none.
pub fn refused(body: &[u8], w: &crate::words::WordBook) -> Refused {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let said = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    if said("code").as_deref() == Some("consent_a") {
        return Refused::Consent(
            v.get("words")
                .and_then(|x| ConsentWords::read(x).ok())
                .filter(ConsentWords::drawable),
        );
    }
    Refused::Said(
        said("line")
            .or_else(|| said("message"))
            .unwrap_or_else(|| w.line("voice.call.unavailable").unwrap_or_default()),
    )
}

/// Why a call ended, as the relay says, in the app's words.
pub fn ended_line(reason: &str, w: &crate::words::WordBook) -> String {
    let key = match reason {
        "credits" => "voice.call.ended_credits",
        "time" => "voice.call.ended_limit",
        "day" => "voice.minutes_out",
        _ => "voice.call.ended",
    };
    w.line(key).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    /// Words that draw nothing are none, even under their own hash (table B, B2g/B2h): no screen.
    #[test]
    fn consent_words_that_draw_nothing_are_not_drawn_even_hashed() {
        let mut w = ConsentWords {
            lang: "en".into(),
            version: "1".into(),
            title: "Talk to your taf".into(),
            body: "Your voice stays here.".into(),
            allow: "Allow".into(),
            not_now: "Not now".into(),
            sha256: String::new(),
        };
        w.sha256 = w.hash();
        assert!(w.drawable());
        w.not_now = "\u{200B}".into();
        w.sha256 = w.hash();
        assert!(!w.drawable());
    }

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

    fn en() -> crate::words::WordBook {
        crate::words::WordBook::load(&crate::words::WordBook::default_root(), "en").unwrap()
    }

    fn start(v: &Value) -> Option<VoiceStart> {
        VoiceStart::read(&serde_json::to_vec(v).unwrap())
    }

    #[test]
    fn a_start_opens_only_on_wss_with_its_ticket_and_session_never_printed() {
        let a = contract();
        let s = start(&a["start"]["answer"]).expect("the contract's start");
        assert_eq!(s.max_seconds, 600);
        assert!(s.language_line.is_none());
        let shown = format!("{s:?}");
        assert!(
            !shown.contains(&s.ticket) && !shown.contains(&s.voice_session),
            "{shown}"
        );
        assert_eq!(
            session_path("taf/1 x"),
            "/v1/tafs/taf%2F1%20x/voice/session"
        );
        // The contract's body, and this computer's zone beside it (docs/voice.md: the body may carry
        // the device's `time_zone`, which a call speaks its dates and times in).
        let body: Value = serde_json::from_slice(&start_body("en-GB", "Europe/Tallinn")).unwrap();
        let mut asked = a["start"]["request"].clone();
        asked["time_zone"] = Value::from("Europe/Tallinn");
        assert_eq!(body, asked);
        for (key, to) in [
            ("url", Value::from("ws://voice.example.test")),
            ("url", Value::from("https://voice.example.test")),
            ("url", Value::from("wss://")),
            ("ticket", Value::from(" ")),
            ("voice_session", Value::Null),
            ("max_seconds", Value::from(0)),
            ("call", Value::from(3)),
        ] {
            let mut v = a["start"]["answer"].clone();
            v[key] = to;
            assert_eq!(start(&v), None, "{key}");
        }
    }

    #[test]
    fn the_minutes_line_is_whole_minutes_else_credits_else_none() {
        let w = en();
        let mut v = contract()["start"]["answer"].clone();
        assert_eq!(
            start(&v).unwrap().minutes_line(&w).unwrap(),
            "Included minutes left this month: 10"
        );
        v["included_seconds_left"] = Value::from(119);
        assert!(start(&v)
            .unwrap()
            .minutes_line(&w)
            .unwrap()
            .ends_with(": 1"));
        v["included_seconds_left"] = Value::from(59);
        assert_eq!(
            start(&v).unwrap().minutes_line(&w).unwrap(),
            "This call uses credits: 20 a minute."
        );
        v["credits_per_minute"] = Value::Null;
        assert_eq!(start(&v).unwrap().minutes_line(&w), None);
        // The day's cap is never the minutes left.
        let mut d = contract()["start"]["answer"].clone();
        d["included_seconds_left"] = Value::Null;
        d["credits_per_minute"] = Value::Null;
        assert_eq!(start(&d).unwrap().minutes_line(&w), None);
    }

    #[test]
    fn a_language_line_is_kept_as_written_and_a_blank_one_is_none() {
        let a = contract();
        let mut v = a["start"]["answer"].clone();
        v["language_line"] = a["start_language_line"]["language_line"].clone();
        assert_eq!(
            start(&v).unwrap().language_line.as_ref(),
            a["start_language_line"]["language_line"]
                .as_str()
                .map(String::from)
                .as_ref()
        );
        v["language_line"] = Value::from("  ");
        assert_eq!(start(&v).unwrap().language_line, None);
    }

    #[test]
    fn a_refusal_says_tafs_clouds_words_and_consent_a_asks_again() {
        let w = en();
        for r in contract()["refused"].as_array().unwrap() {
            let got = refused(&serde_json::to_vec(r).unwrap(), &w);
            match r["code"].as_str().unwrap() {
                "consent_a" => assert_eq!(got, Refused::Consent(None)),
                _ => assert_eq!(got, Refused::Said(r["line"].as_str().unwrap().into())),
            }
        }
        let words = contract()["consent_read"]["words"].clone();
        let with = serde_json::json!({"code": "consent_a", "words": words});
        assert!(matches!(
            refused(&serde_json::to_vec(&with).unwrap(), &w),
            Refused::Consent(Some(_))
        ));
        // An older tafs cloud's message, then the app's own line for none.
        let old = br#"{"code":"voice_open","message":"A call is already open."}"#;
        assert_eq!(
            refused(old, &w),
            Refused::Said("A call is already open.".into())
        );
        assert_eq!(
            refused(b"<html>", &w),
            Refused::Said("Voice isn't available right now. Try again in a moment.".into())
        );
    }

    #[test]
    fn an_ended_call_says_why() {
        let w = en();
        assert!(ended_line("credits", &w).contains("ran out"));
        assert_eq!(ended_line("time", &w), "The call reached its time limit.");
        assert_eq!(ended_line("day", &w), "No voice minutes left today.");
        assert_eq!(ended_line("hangup", &w), "The call ended.");
    }
}
