//! What else waits in Needs you, from Home: a step a taf handed its owner (`TafsCloud.YourStep`,
//! `your_steps`) and Coach's chats waiting on their person (`CoachWaiting`, `coach_waiting`,
//! with "Set all aside", `coach_waiting_clear`). Read as the iPad's decoders read them: a step
//! without its `handoff` fails Home, as Swift's synthesized decoder does; a Coach wait never does.

use serde::de::{Deserialize, Deserializer, Error};
use serde_json::Value;

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn trimmed(v: &Value, key: &str) -> String {
    text(v, key).trim().to_string()
}

/// A step a taf handed its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YourStep {
    pub handoff: String,
    pub run: String,
    /// The chat that asked (`session`), for an app to go back to once the step is answered on
    /// Needs you: only the person's own chat with this taf. None for a step from another member's
    /// run, a door's or a schedule's. Read, not yet used: this computer doesn't send a step's
    /// answer (`Act::AnswerStep` signs nothing here), so there's no answer to go back after.
    pub session: Option<String>,
    /// The taf it's on, by tafs cloud's id and name.
    pub taf: Option<(String, String)>,
    pub what: String,
    pub why: String,
    pub link: Option<String>,
    pub link_host: Option<String>,
    pub title: String,
    pub done: String,
    pub skip: String,
    pub open: Option<String>,
}

impl<'de> Deserialize<'de> for YourStep {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let handoff = v
            .get("handoff")
            .and_then(Value::as_str)
            .ok_or_else(|| D::Error::custom("a step without its handoff"))?
            .to_string();
        let optional = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let words = v.get("words").cloned().unwrap_or(Value::Null);
        Ok(YourStep {
            handoff,
            run: text(&v, "run"),
            session: Some(trimmed(&v, "session")).filter(|s| !s.is_empty()),
            taf: v
                .get("taf")
                .and_then(|t| Some((t.get("id")?.as_str()?.to_string(), text(t, "name")))),
            what: text(&v, "what"),
            why: text(&v, "why"),
            link: optional("link"),
            link_host: optional("link_host"),
            title: text(&words, "title"),
            done: text(&words, "done"),
            skip: text(&words, "skip"),
            open: words
                .get("open")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }
}

impl YourStep {
    /// `openLink`: the vendor's page only as tafs cloud vouched for it: an https link whose own
    /// host is tafs cloud's `link_host`, compared as each reads in ASCII (punycode), with the
    /// button's words. Anything else is no button. The link it gives is the parsed URL's own
    /// serialization, the one checked, as the iPad keeps and opens its parsed `URL`; the host it
    /// gives is the line under the button, in the ruled form ([`crate::chat_links::host_shown`]):
    /// a label mixing scripts as punycode alone, never letters that pass for another name.
    pub fn open_link(&self) -> Option<(String, String, String)> {
        let (link, host) = (self.link.as_ref()?, self.link_host.as_ref()?);
        let words = self.open.as_ref().filter(|w| !w.is_empty())?;
        if host.is_empty() || host.contains([':', '/', '\\', '@', '?', '#', '%', ' ']) {
            return None;
        }
        let vouched = idna::domain_to_ascii(host).ok()?;
        let url = url::Url::parse(link).ok()?;
        // What opens is the URL as checked, never the string as sent: another parser (GLib's,
        // under the launcher) may read the raw string's host differently, as it does `\@`.
        if !url.scheme().eq_ignore_ascii_case("https")
            || !url.host_str()?.eq_ignore_ascii_case(&vouched)
        {
            return None;
        }
        let shown = crate::chat_links::host_shown(&url)?;
        Some((url.as_str().to_string(), shown, words.clone()))
    }
}

/// A Coach chat waiting on its person: tafs cloud's line, its way in, and its "Set aside".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoachWaiting {
    pub taf: String,
    pub session: String,
    pub line: String,
    pub open: String,
    pub set_aside: String,
}

impl<'de> Deserialize<'de> for CoachWaiting {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let words = v.get("words").cloned().unwrap_or(Value::Null);
        Ok(CoachWaiting {
            taf: text(&v, "taf"),
            session: text(&v, "session"),
            line: trimmed(&words, "line"),
            open: trimmed(&words, "open"),
            set_aside: trimmed(&words, "set_aside"),
        })
    }
}

impl CoachWaiting {
    /// Listed only with its chat and both of tafs cloud's lines.
    pub fn usable(&self) -> bool {
        !self.session.is_empty() && !self.line.is_empty() && !self.open.is_empty()
    }
}

/// "Set all aside": its button, the ask's title, its words, and its yes and no.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoachWaitingClear {
    pub button: String,
    pub title: String,
    pub text: String,
    pub yes: String,
    pub no: String,
}

impl<'de> Deserialize<'de> for CoachWaitingClear {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        let words = v.get("words").cloned().unwrap_or(Value::Null);
        Ok(CoachWaitingClear {
            button: trimmed(&words, "button"),
            title: trimmed(&words, "title"),
            text: trimmed(&words, "text"),
            yes: trimmed(&words, "yes"),
            no: trimmed(&words, "no"),
        })
    }
}

impl CoachWaitingClear {
    pub fn usable(&self) -> bool {
        !self.button.is_empty() && !self.title.is_empty() && !self.yes.is_empty()
    }
}

/// Where one waiting chat is set aside, or every one with none (`setAsidePath`): tafs cloud's
/// "not now", never an approval. Nothing is signed.
pub fn set_aside_path(session: Option<&str>) -> String {
    match session {
        Some(s) => format!(
            "/v1/home/coach-waiting/{}/set-aside",
            crate::access::escaped(s)
        ),
        None => "/v1/home/coach-waiting/set-aside".into(),
    }
}

/// What setting chats aside did (`SetAside`): the chats it ended. None when the answer can't be
/// read as an object; a field it can't read is empty, as the iPad's.
pub fn read_set_aside(body: &[u8]) -> Option<Vec<String>> {
    let v: Value = serde_json::from_slice(body).ok()?;
    v.as_object()?;
    Some(
        v.get("set_aside")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
    )
}

/// A Card unit request (`TafsCloud.CardUnitException`, `card_unit_exceptions` on Home): a taf asked
/// for more of a Card's unit than it allows, and tafs cloud's words for it. Every field is the
/// iPad's `let`, so one missing fails Home, as the iPad's synthesized decoder does.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CardUnitException {
    pub id: String,
    pub kind: String,
    /// The tafs cloud taf it's for.
    pub taf: String,
    pub name: String,
    pub title: String,
    pub words: String,
    pub history: String,
    /// "Discuss with Coach": for someone who may use Coach and manages the taf.
    pub action_title: String,
    pub coach_text: String,
    /// "Dismiss": signed like a refusal.
    pub dismiss_title: String,
    pub can_approve_once: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_aside_is_tafs_cloud_s_and_signs_nothing() {
        assert_eq!(
            set_aside_path(Some("s 1/x")),
            "/v1/home/coach-waiting/s%201%2Fx/set-aside"
        );
        assert_eq!(set_aside_path(None), "/v1/home/coach-waiting/set-aside");
        for p in [set_aside_path(Some("s1")), set_aside_path(None)] {
            assert!(!crate::signed::signed("POST", &p), "{p}");
        }
        assert_eq!(
            read_set_aside(br#"{"set_aside":["s1","s2"],"withdrawn":1}"#).unwrap(),
            ["s1", "s2"]
        );
        assert_eq!(
            read_set_aside(br#"{"already":true}"#).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(read_set_aside(b"[]"), None);
        let clear: CoachWaitingClear = serde_json::from_str(
            r#"{"words":{"button":"Set all aside","title":"End 2?","text":" Their asks go. ","yes":"End them","no":"Keep"}}"#,
        )
        .unwrap();
        assert_eq!(
            (clear.text.as_str(), clear.no.as_str()),
            ("Their asks go.", "Keep")
        );
    }

    fn step_link(link: &str, host: &str) -> Option<String> {
        let s: YourStep = serde_json::from_value(serde_json::json!({
            "handoff": "h1", "link": link, "link_host": host, "words": {"open": "Open"}
        }))
        .unwrap();
        s.open_link().map(|(_, shown, _)| shown)
    }

    /// The host Home sends is punycode (the runtime's WHATWG `hostname`) while the link stays as
    /// written; either form matches the other in ASCII, and the line under the button shows the
    /// ruled form: one script as letters with the punycode beside them, mixed or unlisted as
    /// punycode alone, ASCII as it is. Batch 54's six steps come first.
    #[test]
    fn a_step_s_host_matches_in_ascii_and_shows_in_the_ruled_form() {
        for (link, host, shown) in [
            ("https://аррӏе.com/billing", "xn--80ak6aa92e.com", "аррӏе.com (xn--80ak6aa92e.com)"),
            ("https://xn--80ak6aa92e.com/billing", "xn--80ak6aa92e.com", "аррӏе.com (xn--80ak6aa92e.com)"),
            ("https://pаypal.com/billing", "xn--pypal-4ve.com", "xn--pypal-4ve.com"),
            ("https://café.example/billing", "xn--caf-dma.example", "café.example (xn--caf-dma.example)"),
            (
                "https://login.microsoftonline.com.account-verify-security-check-portal.example/billing",
                "login.microsoftonline.com.account-verify-security-check-portal.example",
                "login.microsoftonline.com.account-verify-security-check-portal.example",
            ),
            ("https://dashboard.stripe.com/b", "dashboard.stripe.com", "dashboard.stripe.com"),
            // A host sent in letters matches too.
            ("https://café.example/billing", "café.example", "café.example (xn--caf-dma.example)"),
            ("https://pаypal.com/billing", "pаypal.com", "xn--pypal-4ve.com"),
            ("https://faß.example/a", "xn--fa-hia.example", "faß.example (xn--fa-hia.example)"),
            ("https://col·legi.cat/a", "xn--collegi-xma.cat", "xn--collegi-xma.cat"),
            ("https://аօ.example/a", "xn--80a69d.example", "xn--80a69d.example"),
            ("https://مثال.example/a", "xn--mgbh0fb.example", "مثال.example (xn--mgbh0fb.example)"),
            // An address by number shows as it is.
            ("https://192.0.2.1/a", "192.0.2.1", "192.0.2.1"),
        ] {
            assert_eq!(step_link(link, host).as_deref(), Some(shown), "{link} with {host}");
        }
        for (link, host) in [
            ("https://pаypal.com/billing", "paypal.com"),
            ("https://paypal.com/billing", "xn--pypal-4ve.com"),
            ("https://shop.example/a", "evil.example@shop.example"),
            ("https://shop.example/a", "shop.example/a"),
            ("https://shop.example/a", "shop.example:443"),
        ] {
            assert_eq!(step_link(link, host), None, "{link} with {host}");
        }
    }

    /// Every host of the shared table (`vectors/link-hosts.json`) shows on a step's line as the
    /// host half of its `shown`, with the host given as Home gives it (punycode).
    #[test]
    fn every_host_of_the_shared_table_shows_on_a_step_as_it_says() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../shared/vectors/link-hosts.json"
        );
        let vector: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut checked = 0;
        for c in vector["cases"].as_array().unwrap() {
            let (address, shown) = (c["address"].as_str().unwrap(), c["shown"].as_str().unwrap());
            let u = url::Url::parse(address).unwrap();
            let Some(url::Host::Domain(ascii)) = u.host() else {
                continue;
            };
            let want = match shown.rsplit_once(" (") {
                Some((_, pair)) => {
                    let (letters, _) = idna::domain_to_unicode(ascii);
                    format!("{letters} ({}", pair)
                }
                None => ascii.to_string(),
            };
            assert_eq!(
                step_link(address, ascii).as_deref(),
                Some(want.as_str()),
                "{address}"
            );
            checked += 1;
        }
        assert!(checked > 20, "{checked}");
    }

    #[test]
    fn steps_need_their_handoff_and_coach_waits_never_fail() {
        let s: YourStep = serde_json::from_str(
            r#"{"handoff":"h1","taf":{"id":"t","name":"Refunds"},"what":"Upload the receipt","link":"https://dashboard.stripe.com/x","link_host":"dashboard.stripe.com","words":{"title":"YOUR STEP","done":"Done","skip":"Skip it","open":"Open Stripe"}}"#,
        )
        .unwrap();
        assert_eq!(s.open_link().unwrap().1, "dashboard.stripe.com");
        assert!(serde_json::from_str::<YourStep>(r#"{"what":"x"}"#).is_err());
        // The chat that asked: only a named one. None (blank or missing) and the app stays on Needs you.
        assert_eq!(s.session, None);
        let asked: YourStep =
            serde_json::from_str(r#"{"handoff":"h1","session":" s_9 ","what":"x"}"#).unwrap();
        assert_eq!(asked.session.as_deref(), Some("s_9"));
        let blank: YourStep =
            serde_json::from_str(r#"{"handoff":"h1","session":"  ","what":"x"}"#).unwrap();
        assert_eq!(blank.session, None);
        // A link that isn't https, or whose host isn't tafs cloud's, is no button.
        let bad = YourStep {
            link: Some("http://dashboard.stripe.com".into()),
            ..s.clone()
        };
        assert_eq!(bad.open_link(), None);
        let other = YourStep {
            link: Some("https://evil.test/x".into()),
            ..s.clone()
        };
        assert_eq!(other.open_link(), None);
        // A backslash reads as a slash to the URL parser, and as part of the userinfo to GLib's:
        // the link that opens is the one checked, so its host is the vouched one either way.
        let tricky = YourStep {
            link: Some("https://good.example\\@evil.example/x".into()),
            link_host: Some("good.example".into()),
            ..s.clone()
        };
        assert_eq!(
            tricky.open_link().map(|(url, _, _)| url).as_deref(),
            Some("https://good.example/@evil.example/x")
        );
        let c: CoachWaiting = serde_json::from_str(
            r#"{"session":"s1","words":{"line":" Coach waits ","open":"Open Coach"}}"#,
        )
        .unwrap();
        assert!(c.usable());
        assert_eq!(c.line, "Coach waits");
        let odd: CoachWaiting = serde_json::from_str(r#"[1,2]"#).unwrap();
        assert!(!odd.usable());
        let clear: CoachWaitingClear = serde_json::from_str(
            r#"{"words":{"button":"Set all aside","title":"Set 2 aside?","yes":"Set aside"}}"#,
        )
        .unwrap();
        assert!(clear.usable());
    }
}
