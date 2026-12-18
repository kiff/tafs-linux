//! The AI-data consent (`TafsCloud+AIConsent.swift`, `AIConsentView`, `AIConsentRow`) and Coach's
//! "Show suggestions" setting (`TafsCloud.Suggestions`), both read and changed at tafs cloud as the
//! session, unsigned. Every word of the consent is tafs cloud's.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// `GET`, `POST` (allow) and `DELETE` (withdraw): the consent's route.
pub const CONSENT_PATH: &str = "/v1/me/ai-consent";
/// `GET` and `PUT`: the account's "Show suggestions".
pub const SUGGESTIONS_PATH: &str = "/v1/me/suggestions";

/// The consent screen's words (`AIConsent.Words`), each required, as the iPad's decoder.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConsentWords {
    pub title: String,
    pub lines: Vec<String>,
    pub allow: String,
    pub not_now: String,
    pub withdraw: String,
    /// Account's row once it's given ("AI use: allowed").
    pub given: String,
}

/// The person's consent as tafs cloud keeps it (`TafsCloud.AIConsent`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AIConsent {
    pub given: bool,
    #[serde(default)]
    pub at: Option<String>,
    /// The words' version: a yes is sent with the version it was given to.
    pub version: String,
    pub words: ConsentWords,
    /// For a yes at an earlier version (`given_version`): what's new since it, and the current
    /// version's lines, shown once (`upgrade_screen`). None for a yes at the current version.
    #[serde(default)]
    pub upgrade: Option<ConsentUpgrade>,
}

/// What a yes at an earlier version is shown once (tafs cloud's `upgrade`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConsentUpgrade {
    #[serde(default)]
    pub whats_new: String,
    #[serde(default)]
    pub lines: Vec<String>,
}

impl AIConsent {
    /// `drawable`: a title, the lines, Allow and Not now; anything less is no screen.
    pub fn drawable(&self) -> bool {
        [&self.words.title, &self.words.allow, &self.words.not_now]
            .iter()
            .all(|w| !w.trim().is_empty())
            && !self.words.lines.is_empty()
    }

    /// A yes given to an earlier version, asked again once (the iPad's upgrade sheet): the
    /// consent's screen with what's new over the current lines, whose Allow answers the current
    /// version. None for a yes at the current version, a consent not given (its own screen asks),
    /// or an upgrade with nothing new to show.
    pub fn upgrade_screen(&self) -> Option<AIConsent> {
        let u = self.upgrade.as_ref().filter(|_| self.given)?;
        let whats_new = u.whats_new.trim();
        let lines: Vec<String> = u
            .lines
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
        if whats_new.is_empty() || lines.is_empty() || self.version.trim().is_empty() {
            return None;
        }
        let mut screen = self.clone();
        screen.given = false;
        screen.at = None;
        screen.upgrade = None;
        screen.words.lines = std::iter::once(whats_new.to_string())
            .chain(lines)
            .collect();
        Some(screen).filter(AIConsent::drawable)
    }

    /// Withdraw, in Account, when tafs cloud sent words for it.
    pub fn withdraw(&self) -> Option<&str> {
        Some(self.words.withdraw.as_str()).filter(|w| !w.trim().is_empty())
    }
}

/// `{"consent": …}`, from any of the route's answers, or the consent a refusal carries (a 409 for
/// an older screen's yes, a 403 `ai_consent_required`). None when it can't be read.
pub fn read_consent(body: &[u8]) -> Option<AIConsent> {
    #[derive(Deserialize)]
    struct Answer {
        consent: AIConsent,
    }
    serde_json::from_slice::<Answer>(body)
        .ok()
        .map(|a| a.consent)
}

/// `POST {version}`: Not now on an upgrade, said to tafs cloud, which keeps it for the person and
/// stops serving that version's `upgrade` on every device. The body is Allow's (`allow_body`).
pub const UPGRADE_SEEN_PATH: &str = "/v1/me/ai-consent/upgrade-seen";

/// Allow's body: the version of the words the person read.
pub fn allow_body(version: &str) -> Vec<u8> {
    serde_json::json!({ "version": version })
        .to_string()
        .into_bytes()
}

/// The account's "Show suggestions" (`Suggestions`): on and no words when absent; a field of the
/// wrong kind fails the read, as `decodeIfPresent` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestions {
    pub show: bool,
    pub words: String,
}

impl<'de> Deserialize<'de> for Suggestions {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Suggestions, D::Error> {
        let v = serde_json::Map::<String, Value>::deserialize(d)?;
        let show = match v.get("show") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(serde::de::Error::custom("show isn't a bool")),
        };
        let words = match v.get("words") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(_) => return Err(serde::de::Error::custom("words isn't text")),
        };
        Ok(Suggestions { show, words })
    }
}

/// `{"suggestions": …}`, from `GET` or `PUT`. None when it can't be read.
pub fn read_suggestions(body: &[u8]) -> Option<Suggestions> {
    #[derive(Deserialize)]
    struct Answer {
        suggestions: Suggestions,
    }
    serde_json::from_slice::<Answer>(body)
        .ok()
        .map(|a| a.suggestions)
}

/// `setSuggestions`' body.
pub fn suggestions_body(show: bool) -> Vec<u8> {
    serde_json::json!({ "show": show }).to_string().into_bytes()
}

/// Whether Account's Coach section is drawn: signed in with KIFF, for someone who may use Coach,
/// once the setting is read. Its switch works only for someone who manages Cards
/// (`canManageCards`, none listed counting as allowed).
pub fn switch_enabled(capabilities: Option<&[String]>) -> bool {
    capabilities.is_none_or(|c| c.iter().any(|c| c == "cards.manage"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_read_as_the_ipad_reads_them() {
        assert_eq!(
            read_suggestions(br#"{"suggestions":{}}"#),
            Some(Suggestions {
                show: true,
                words: String::new()
            })
        );
        assert_eq!(
            read_suggestions(br#"{"suggestions":{"show":false,"words":"Off for good."}}"#),
            Some(Suggestions {
                show: false,
                words: "Off for good.".into()
            })
        );
        assert_eq!(read_suggestions(br#"{"suggestions":{"show":"no"}}"#), None);
        assert_eq!(read_suggestions(br#"{}"#), None);
        assert_eq!(suggestions_body(false), br#"{"show":false}"#);
    }

    fn words() -> &'static str {
        r#""words":{"title":"Your data and the AI","lines":["You said yes to this."],"allow":"Allow","not_now":"Not now","withdraw":"Withdraw","given":"AI use: allowed"}"#
    }

    /// A yes given to an earlier version that still lets tafs work: tafs cloud serves it given,
    /// with an `upgrade` (what's new, and the current version's lines). It's asked once: the
    /// screen shows what's new over the current lines, and Allow answers the current version.
    #[test]
    fn a_yes_at_an_earlier_version_is_asked_again_once_with_whats_new() {
        let c = read_consent(
            format!(
                r#"{{"consent":{{"given":true,"version":"5","given_version":"4",{},"upgrade":{{"whats_new":"New: what connected apps return.","lines":["Line one."," ","Line two."]}}}}}}"#,
                words()
            )
            .as_bytes(),
        )
        .unwrap();
        assert!(c.given);
        let screen = c.upgrade_screen().unwrap();
        assert!(!screen.given && screen.drawable());
        assert_eq!(screen.version, "5");
        assert_eq!(
            screen.words.lines,
            vec!["New: what connected apps return.", "Line one.", "Line two."]
        );
        assert_eq!(
            (screen.words.title.as_str(), screen.words.allow.as_str()),
            ("Your data and the AI", "Allow")
        );
        // Not now on it is said to tafs cloud for that version, with Allow's body.
        assert_eq!(UPGRADE_SEEN_PATH, "/v1/me/ai-consent/upgrade-seen");
        // Nothing to ask: the current version given, a consent not given (its own screen asks),
        // or nothing new to show.
        for body in [
            format!(
                r#"{{"consent":{{"given":true,"version":"5",{}}}}}"#,
                words()
            ),
            format!(
                r#"{{"consent":{{"given":false,"version":"5",{},"upgrade":{{"whats_new":"n","lines":["l"]}}}}}}"#,
                words()
            ),
            format!(
                r#"{{"consent":{{"given":true,"version":"5",{},"upgrade":{{"whats_new":" ","lines":["l"]}}}}}}"#,
                words()
            ),
            format!(
                r#"{{"consent":{{"given":true,"version":"5",{},"upgrade":{{"whats_new":"n","lines":[" "]}}}}}}"#,
                words()
            ),
        ] {
            assert!(
                read_consent(body.as_bytes())
                    .unwrap()
                    .upgrade_screen()
                    .is_none(),
                "{body}"
            );
        }
        // An upgrade with a field missing still reads the consent.
        let odd = format!(
            r#"{{"consent":{{"given":true,"version":"5",{},"upgrade":{{"lines":["l"]}}}}}}"#,
            words()
        );
        assert!(read_consent(odd.as_bytes())
            .unwrap()
            .upgrade_screen()
            .is_none());
    }

    #[test]
    fn a_consent_without_its_words_is_no_screen() {
        let mut c = AIConsent {
            given: false,
            at: None,
            version: "1".into(),
            words: ConsentWords {
                title: "T".into(),
                lines: vec!["L".into()],
                allow: "Allow".into(),
                not_now: "Not now".into(),
                withdraw: " ".into(),
                given: "AI use: allowed".into(),
            },
            upgrade: None,
        };
        assert!(c.drawable());
        assert_eq!(c.withdraw(), None);
        c.words.lines.clear();
        assert!(!c.drawable());
        assert_eq!(allow_body("1"), br#"{"version":"1"}"#);
        assert!(switch_enabled(None));
        assert!(!switch_enabled(Some(&["usage.read".to_string()])));
        assert!(switch_enabled(Some(&["cards.manage".to_string()])));
        // KIFF listing nothing this person may do isn't the same as listing none at all: the
        // iPad's `managesCards` is `capabilities.map { contains } ?? true`.
        assert!(!switch_enabled(Some(&[])));
    }
}
