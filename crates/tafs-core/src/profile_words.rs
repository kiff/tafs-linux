//! KIFF's words for a connection's profile (`kiff.words.v2`, the iPad's `ProfileWords`): what the
//! owner reads before approving a connection. KIFF writes them, never Coach or the app. The app
//! shows each line's text verbatim, in order, and `kind` only groups and styles it.
//!
//! They're read from KIFF with the person's own session, for the `kiff.profile.v1` in the
//! grant's request (`POST /v1/profiles/words`, the profile's canonical form as its body), and
//! checked before they're shown: KIFF's digest of the profile must be the profile's, and the
//! words' own digest theirs.
//!
//! They're asked for in the app's own language (`?lang=`, its words' folder) when it isn't English
//! and KIFF knows it; KIFF says the language inside the words (`lang`, none for English), so their
//! digest covers it. The app never translates a line: what KIFF answered is what's drawn and signed.

use serde_json::Value;

use crate::jcs;
use crate::words::{WordBook, WordsError};

/// The words this app reads. It asks for v2 (`?v=2`): v1's lines less KIFF's own bookkeeping, as "isn't pinned to a version,
/// so KIFF checks it daily", which KIFF doesn't. It takes either, and shows and signs whichever KIFF sent, as the phones do.
pub const VERSIONS: [&str; 2] = ["kiff.words.v1", "kiff.words.v2"];

/// Where they're read: KIFF, as the session.
pub const PATH: &str = "/v1/profiles/words";

/// The languages KIFF writes words in, by the app's words' folder names. English is asked for
/// with no `lang`.
pub const LANGS: &[&str] = &[
    "en", "ar", "az", "bg", "bn", "ca", "cs", "de", "dv", "dz", "el", "es", "et", "fr", "he", "hi",
    "hr", "hu", "hy", "id", "it", "ja", "ka", "km", "ko", "lo", "lt", "lv", "mk", "mn", "ne", "nl",
    "pl", "pt", "pt-BR", "ro", "si", "sk", "sl", "sq", "sr-Latn", "ta", "tg", "th", "tk", "tr",
    "ur", "vi", "zh-Hant",
];

/// The `lang` to ask KIFF for, given the app's language (its words' folder): none for English,
/// and none for a language KIFF doesn't know, which is then asked for in English.
pub fn lang(app_language: &str) -> Option<&'static str> {
    LANGS
        .iter()
        .find(|l| **l == app_language)
        .copied()
        .filter(|l| *l != "en")
}

/// The path asked: `PATH?v=2`, with `&lang=` only for a language other than English.
pub fn path(lang: Option<&str>) -> String {
    match lang {
        Some(l) if l != "en" => format!("{PATH}?v=2&lang={l}"),
        _ => format!("{PATH}?v=2"),
    }
}

/// Whether to ask again in English, with no `lang`: KIFF refused (400) a language it was asked for.
/// A 400 to a request in English is KIFF's answer as it stands.
pub fn ask_in_english(status: u16, sent_lang: Option<&str>) -> bool {
    status == 400 && sent_lang.is_some()
}

/// One line, verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The operation it's about; none for a line about the whole connection ("unpinned").
    pub op: Option<String>,
    pub kind: String,
    pub text: String,
}

impl Line {
    /// What KIFF can't check for this connection, probation and an unpinned vendor: in amber.
    pub fn caution(&self) -> bool {
        matches!(self.kind.as_str(), "missing" | "probation" | "unpinned")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileWords {
    pub lines: Vec<Line>,
    pub profile_sha256: String,
    pub words_sha256: String,
    /// The words' language as KIFF's answer says it (`words.lang`), none for English. Never the
    /// language asked for: only what the digest covers.
    pub lang: Option<String>,
}

impl ProfileWords {
    /// What an approval signs of these words (`kiff_profile`): both digests, and `words_lang` only
    /// when KIFF's words carried a language. English signs none.
    pub fn kiff_profile(&self) -> Value {
        let mut out = serde_json::Map::new();
        out.insert("profile_sha256".into(), self.profile_sha256.clone().into());
        out.insert("words_sha256".into(), self.words_sha256.clone().into());
        if let Some(lang) = &self.lang {
            out.insert("words_lang".into(), lang.clone().into());
        }
        Value::Object(out)
    }
}

/// Why KIFF's answer isn't shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// KIFF answered something that isn't words this app reads.
    NotWords,
    /// The words are for another profile than the one shown.
    OtherProfile,
    /// The words aren't the ones their digest names.
    WordsChanged,
}

impl Failure {
    /// The iPad's words for it.
    pub fn words(self, w: &WordBook) -> Result<String, WordsError> {
        w.line(match self {
            Failure::NotWords => "connect.kiff_words_connection_could_not",
            Failure::OtherProfile => "connect.words_another_connection_than_one",
            Failure::WordsChanged => "kiff.kiff_words_do_not_match",
        })
    }
}

/// The body KIFF is sent: the profile's canonical form. None for a profile with none.
pub fn body(profile: &Value) -> Option<Vec<u8>> {
    jcs::canonical(profile).ok().map(String::into_bytes)
}

/// KIFF's answer to `POST /v1/profiles/words`, checked against `profile`, the profile the owner
/// is shown: its digest, the words' version and their own digest (`ProfileWords.checked`).
pub fn checked(answer: &[u8], profile: &Value) -> Result<ProfileWords, Failure> {
    let a: Value = serde_json::from_slice(answer).map_err(|_| Failure::NotWords)?;
    let words = a.get("words").ok_or(Failure::NotWords)?;
    let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    if !words
        .get("v")
        .and_then(Value::as_str)
        .is_some_and(|v| VERSIONS.contains(&v))
    {
        return Err(Failure::NotWords);
    }
    // The language is read from the words themselves, where the digest covers it.
    let lang = match words.get("lang") {
        None => None,
        Some(Value::String(l)) => Some(l.clone()),
        Some(_) => return Err(Failure::NotWords),
    };
    let (Some(profile_sha), Some(words_sha), Some(raw)) = (
        str_of(&a, "profile_sha256"),
        str_of(&a, "words_sha256"),
        words.get("lines").and_then(Value::as_array),
    ) else {
        return Err(Failure::NotWords);
    };
    if jcs::digest(profile).map_err(|_| Failure::OtherProfile)? != profile_sha {
        return Err(Failure::OtherProfile);
    }
    if jcs::digest(words).map_err(|_| Failure::WordsChanged)? != words_sha {
        return Err(Failure::WordsChanged);
    }
    let lines = raw
        .iter()
        .map(|l| {
            Some(Line {
                op: str_of(l, "op"),
                kind: str_of(l, "kind")?,
                text: str_of(l, "text")?,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(Failure::NotWords)?;
    Ok(ProfileWords {
        lines,
        profile_sha256: profile_sha,
        words_sha256: words_sha,
        lang,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: [&str; 5] = [
        "gmail-drafts",
        "holded-invoices",
        "notion-pages",
        "slack-messages",
        "stripe-refunds",
    ];

    /// KIFF's `kiff.profile.v1` / `kiff.words.v1` vectors, as the iPad keeps them.
    fn vector(name: &str) -> (Value, Vec<u8>) {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/profile");
        let profile = std::fs::read(format!("{dir}/{name}.json")).unwrap();
        let expected = std::fs::read(format!("{dir}/{name}.expected.json")).unwrap();
        (serde_json::from_slice(&profile).unwrap(), expected)
    }

    /// Each vector: the profile's digest is KIFF's, its words check, in order, verbatim.
    #[test]
    fn the_golden_vectors() {
        for name in VECTORS {
            let (profile, expected) = vector(name);
            let answer: Value = serde_json::from_slice(&expected).unwrap();
            assert_eq!(
                Some(jcs::digest(&profile).unwrap().as_str()),
                answer["profile_sha256"].as_str(),
                "{name}"
            );
            let words = checked(&expected, &profile).unwrap();
            assert_eq!(
                Some(words.words_sha256.as_str()),
                answer["words_sha256"].as_str(),
                "{name}"
            );
            let lines = answer["words"]["lines"].as_array().unwrap();
            assert!(!words.lines.is_empty(), "{name}");
            assert_eq!(
                words
                    .lines
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<Vec<_>>(),
                lines
                    .iter()
                    .map(|l| l["text"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                "{name}"
            );
            assert_eq!(
                words.lines.iter().map(|l| l.op.clone()).collect::<Vec<_>>(),
                lines
                    .iter()
                    .map(|l| l["op"].as_str().map(str::to_string))
                    .collect::<Vec<_>>(),
                "{name}: a line about the whole connection has no op"
            );
            // The body sent is the profile's canonical form.
            assert_eq!(
                body(&profile).unwrap(),
                jcs::canonical(&profile).unwrap().into_bytes()
            );
        }
    }

    /// KIFF's own `kiff.words.v2` answers for the same five profiles.
    /// Attack: the words asked for are drawn by a list of the app's own, or signed under version 1's digest, so what was
    /// read isn't what was signed.
    #[test]
    fn version_2_is_read_as_kiff_writes_it_and_signs_its_own_digest() {
        for name in VECTORS {
            let (profile, first) = vector(name);
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/profile/v2");
            let answer = std::fs::read(format!("{dir}/{name}.expected.json")).unwrap();
            let kiff: Value = serde_json::from_slice(&answer).unwrap();
            assert_eq!(kiff["words"]["v"], "kiff.words.v2");
            let words = checked(&answer, &profile).unwrap();
            let sent: Vec<_> = kiff["words"]["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["text"].as_str().unwrap())
                .collect();
            let drawn: Vec<_> = words.lines.iter().map(|l| l.text.as_str()).collect();
            assert_eq!(drawn, sent, "{name}");
            assert!(words.lines.iter().all(|l| l.kind != "unpinned"), "{name}");
            assert_eq!(words.kiff_profile()["words_sha256"], kiff["words_sha256"]);
            // A server that answers version 1 all the same is still read, and signed as it answered.
            let old = checked(&first, &profile).unwrap();
            assert_ne!(old.words_sha256, words.words_sha256, "{name}");
        }
    }

    #[test]
    fn words_for_another_profile_or_changed_are_refused() {
        let (profile, expected) = vector("stripe-refunds");
        let (other, _) = vector("gmail-drafts");
        assert_eq!(checked(&expected, &other), Err(Failure::OtherProfile));
        let mut changed: Value = serde_json::from_slice(&expected).unwrap();
        changed["words"]["lines"][0]["text"] = Value::from("Refund everything.");
        assert_eq!(
            checked(&serde_json::to_vec(&changed).unwrap(), &profile),
            Err(Failure::WordsChanged)
        );
        let mut version: Value = serde_json::from_slice(&expected).unwrap();
        version["words"]["v"] = Value::from("kiff.words.v3");
        assert_eq!(
            checked(&serde_json::to_vec(&version).unwrap(), &profile),
            Err(Failure::NotWords)
        );
        assert_eq!(checked(b"nope", &profile), Err(Failure::NotWords));
    }

    /// KIFF's answer for `name`, its words in French: `lang` inside the words, a line in French,
    /// and the words' digest computed again over them, as KIFF does.
    fn in_french(name: &str) -> (Value, Vec<u8>, String) {
        let (profile, expected) = vector(name);
        let mut answer: Value = serde_json::from_slice(&expected).unwrap();
        answer["words"]["lang"] = Value::from("fr");
        let text = "Rembourse un paiement, jusqu'au montant pay\u{e9}.".to_string();
        answer["words"]["lines"][0]["text"] = Value::from(text.clone());
        answer["words_sha256"] = Value::from(jcs::digest(&answer["words"]).unwrap());
        (profile, serde_json::to_vec(&answer).unwrap(), text)
    }

    #[test]
    fn french_words_are_drawn_and_sign_their_language() {
        let (profile, answer, text) = in_french("stripe-refunds");
        let words = checked(&answer, &profile).unwrap();
        assert_eq!(words.lang.as_deref(), Some("fr"));
        assert_eq!(words.lines[0].text, text);
        let a: Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(
            words.kiff_profile(),
            serde_json::json!({
                "profile_sha256": a["profile_sha256"],
                "words_sha256": a["words_sha256"],
                "words_lang": "fr",
            })
        );
        // The language is under the digest: changed, the words don't check.
        let mut other: Value = a.clone();
        other["words"]["lang"] = Value::from("de");
        assert_eq!(
            checked(&serde_json::to_vec(&other).unwrap(), &profile),
            Err(Failure::WordsChanged)
        );
    }

    #[test]
    fn english_words_sign_no_language() {
        for name in VECTORS {
            let (profile, expected) = vector(name);
            let words = checked(&expected, &profile).unwrap();
            assert_eq!(words.lang, None, "{name}");
            let signed = words.kiff_profile();
            let keys: Vec<&String> = signed.as_object().unwrap().keys().collect();
            assert_eq!(keys, ["profile_sha256", "words_sha256"], "{name}");
            assert!(!jcs::canonical(&signed).unwrap().contains("words_lang"));
        }
    }

    #[test]
    fn a_language_that_isnt_a_string_is_not_words() {
        let (profile, expected) = vector("gmail-drafts");
        for lang in [Value::from(1), Value::Null, serde_json::json!(["fr"])] {
            let mut answer: Value = serde_json::from_slice(&expected).unwrap();
            answer["words"]["lang"] = lang;
            answer["words_sha256"] = Value::from(jcs::digest(&answer["words"]).unwrap());
            assert_eq!(
                checked(&serde_json::to_vec(&answer).unwrap(), &profile),
                Err(Failure::NotWords)
            );
        }
    }

    #[test]
    fn the_language_asked_for_is_the_apps_own() {
        assert_eq!(lang("fr"), Some("fr"));
        assert_eq!(path(lang("fr")), "/v1/profiles/words?v=2&lang=fr");
        assert_eq!(lang("en"), None);
        assert_eq!(path(lang("en")), "/v1/profiles/words?v=2");
        assert_eq!(path(None), "/v1/profiles/words?v=2");
        assert_eq!(path(Some("en")), "/v1/profiles/words?v=2");
        // Not a language KIFF knows: asked for in English.
        assert_eq!(lang("xx"), None);
        assert_eq!(lang("pt_BR"), None);
        // The folders with a region or a script are asked for by that folder's name.
        for (tag, folder) in [
            ("pt_BR.UTF-8", "pt-BR"),
            ("zh_TW", "zh-Hant"),
            ("zh-Hant", "zh-Hant"),
            ("sr_RS@latin", "sr-Latn"),
            ("sr-Latn", "sr-Latn"),
        ] {
            let app = crate::language::words_language(tag).unwrap();
            assert_eq!(app, folder, "{tag}");
            assert_eq!(lang(app), Some(folder), "{tag}");
            assert_eq!(
                path(lang(app)),
                format!("/v1/profiles/words?v=2&lang={folder}"),
                "{tag}"
            );
        }
        assert_eq!(path(lang("pt")), "/v1/profiles/words?v=2&lang=pt");
        // Every language the app ships, KIFF knows.
        for l in crate::words::SHIPPED {
            assert!(LANGS.contains(&l), "{l}");
        }
        // The path asked stays one this computer may send as the session.
        assert!(!crate::signed::signed("POST", &path(Some("fr"))));
    }

    #[test]
    fn a_refused_language_is_asked_again_in_english() {
        assert!(ask_in_english(400, Some("fr")));
        assert!(!ask_in_english(400, None));
        assert!(!ask_in_english(200, Some("fr")));
        assert!(!ask_in_english(401, Some("fr")));
        assert!(!ask_in_english(500, Some("fr")));
    }

    #[test]
    fn what_kiff_cant_check_is_a_caution() {
        let line = |kind: &str| Line {
            op: None,
            kind: kind.into(),
            text: String::new(),
        };
        assert!(line("unpinned").caution() && line("probation").caution());
        assert!(line("missing").caution());
        assert!(!line("does").caution());
    }
}
