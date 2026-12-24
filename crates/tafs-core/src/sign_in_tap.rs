//! Signing in to an app from this computer by a tap, with no fingerprint and no phone: only where planque's own grant says that
//! signing in gives nothing by itself (`sign_in_tap`). The person's own session opens the app's page
//! (`POST …/grants/{id}/sign-in/open`), the browser comes back to `tafs://planque/signed-in` with a one-use code, and the same
//! session finishes it (`…/sign-in/confirm`). planque holds the sign-in unused: no tool of it is connected, and what a taf may do
//! there is approved with its Card, by a signature, as ever.
//!
//! tafs cloud is asked first and told after, as for any approval (`setup_approval`): it says that this one is a tap (`tap: true`)
//! and for which request, and what came of it is read from planque's record and never believed from here. No answer to Coach is
//! built on this computer.

use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::access::escaped as segment;
use crate::coach::{Component, Kind};
use crate::connections::{Browser, Grant};

/// How long planque keeps a sign-in page and its code: a link back after it is nobody's.
const LIFETIME: Duration = Duration::from_secs(60 * 60);

/// planque's refusal of a tap: this sign-in is approved with a signature, as before.
const NEEDS_SIGNATURE: &str = "signature_required";

/// planque's word for an app that refused to have tafs sign people in.
const VENDOR_REFUSED: &str = "vendor_refused_client";

/// One sign-in a tap opens: the grant and the digest its card was drawn from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tap {
    pub grant: String,
    pub digest: String,
    /// The app, as the card names it, else as planque does.
    pub app: Option<String>,
}

impl Tap {
    /// The tap a waiting card gives, from planque's grant as it was served: none where the grant doesn't say so, isn't the one
    /// the card names, asks for anything beyond the sign-in, or isn't what its digest covers.
    pub fn of(c: &Component, grant: Option<&Grant>) -> Option<Tap> {
        let g = grant?;
        let mine = matches!(c.kind, Kind::Approval | Kind::SignIn)
            && c.grant.as_deref() == Some(g.id.as_str())
            && c.draft.is_none()
            && c.waits.as_deref().is_none_or(|w| w == "owner");
        let bare = g.sign_in_tap
            // planque takes its mark off once it's connected. Which of its states come before that is planque's to know.
            && !g.connected()
            && g.request.tools.is_empty()
            && g.request.browser == Browser::None
            && g.profile.is_none()
            && g.setup_reads_ask.is_none();
        (mine && bare && g.digest_matches && crate::asks::is_grant_id(&g.id)).then(|| Tap {
            grant: g.id.clone(),
            digest: g.digest.clone(),
            app: [c.service.as_deref(), Some(g.vendor())]
                .into_iter()
                .flatten()
                .find(|a| !a.trim().is_empty())
                .map(str::to_string),
        })
    }

    /// Pressed: what the card showed, for tafs cloud to hold against what planque has now (`setup_approval::ask_path`).
    pub fn ask_body(&self, session: &str) -> Vec<u8> {
        object(&[
            ("grant", &self.grant),
            ("shown_digest", &self.digest),
            ("session", session),
        ])
    }

    /// planque's first step, and its body: the request as it was shown.
    pub fn open(&self, tenant: &str) -> (String, Vec<u8>) {
        (
            self.path(tenant, "open"),
            object(&[("digest", &self.digest)]),
        )
    }

    /// planque's second step, with the code that came back.
    pub fn confirm(&self, tenant: &str, code: &str) -> (String, Vec<u8>) {
        (self.path(tenant, "confirm"), object(&[("confirm", code)]))
    }

    fn path(&self, tenant: &str, step: &str) -> String {
        format!(
            "/v1/accounts/{}/grants/{}/sign-in/{step}",
            segment(tenant),
            segment(&self.grant)
        )
    }
}

fn object(fields: &[(&str, &str)]) -> Vec<u8> {
    let o: Map<String, Value> = fields
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| (k.to_string(), Value::String(v.to_string())))
        .collect();
    serde_json::to_vec(&Value::Object(o)).unwrap_or_default()
}

/// What tafs cloud said to the tap, before anything is opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// Open it: with the ask to report on, for an approval's card; with none for a sign-in's, which is asked again after.
    Open {
        ask: Option<String>,
    },
    /// It's settled already, or the card is out of date, with tafs cloud's own words.
    Settled {
        note: Option<String>,
    },
    ReadAgain {
        note: Option<String>,
    },
    /// This one takes a signature after all: today's way.
    Signature,
}

impl Said {
    /// tafs cloud's answer, for exactly this tap: an ask for another grant, another request or another step opens nothing.
    pub fn read(body: &[u8], tap: &Tap) -> Said {
        let v: Value = serde_json::from_slice(body).unwrap_or_default();
        let note = v["note"]
            .as_str()
            .filter(|n| !n.trim().is_empty())
            .map(str::to_string);
        match v["outcome"].as_str() {
            Some("sign_in") => Said::Open { ask: None },
            Some("answered") => Said::Settled { note },
            Some("read_again") => Said::ReadAgain { note },
            Some("sign") => {
                let ask = &v["ask"];
                let same = ask["step"] == "connect"
                    && ask["tap"] == Value::Bool(true)
                    && ask["planque"]["grant"] == tap.grant.as_str()
                    && ask["planque"]["body"]["digest"] == tap.digest.as_str()
                    && ask["planque"]["body"].get("kiff_profile").is_none();
                match ask["id"].as_str().filter(|id| !id.is_empty() && same) {
                    Some(id) => Said::Open {
                        ask: Some(id.to_string()),
                    },
                    None => Said::Signature,
                }
            }
            _ => Said::Signature,
        }
    }
}

/// planque's answer to the first step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// The app's own page, for the browser.
    Page(String),
    /// The person is signed in there already: planque's one-use code, with no page.
    Held(String),
    /// Today's way: planque takes a signature for this one.
    Signature,
    /// It didn't open: planque's words when it sent any.
    No(Option<String>),
}

impl Opened {
    pub fn read(status: u16, body: &[u8]) -> Opened {
        let v: Value = serde_json::from_slice(body).unwrap_or_default();
        let said = |k: &str| {
            v[k].as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
        };
        if status == 409 && v["code"] == NEEDS_SIGNATURE {
            return Opened::Signature;
        }
        if !(200..300).contains(&status) {
            // An app that doesn't let tafs sign in: planque's own sentence says that nobody can change it from here, as the
            // phones show it, and never "try again".
            let refused = v["code"] == VENDOR_REFUSED;
            return Opened::No(said("words").or_else(|| said("error").filter(|_| refused)));
        }
        if let Some(page) = said("sign_in_url") {
            return if is_page(&page) {
                Opened::Page(page)
            } else {
                Opened::No(None)
            };
        }
        match said("confirm").filter(|c| is_code(c) && v["status"] == "signed_in") {
            Some(code) => Opened::Held(code),
            None => Opened::No(None),
        }
    }
}

/// Why planque opened no page, for the log on this computer: its status and its code, and which kind of answer it was. Never an
/// address, a name or its words.
pub fn why(status: u16, body: &[u8]) -> String {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let code = v["code"].as_str().unwrap_or("no code");
    let code: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ' ')
        .take(40)
        .collect();
    let page = match v["sign_in_url"].as_str() {
        Some(p) if is_page(p) => "a page",
        Some(_) => "an address that isn't a web page",
        None => "no page",
    };
    format!("{status}, {code}, {page}")
}

/// An app's sign-in page: a web address over HTTPS, with no person in it, so nothing else on this computer is ever opened.
fn is_page(link: &str) -> bool {
    url::Url::parse(link).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
    })
}

/// planque's one-use code, as it makes them: letters, digits, `-` and `_`.
fn is_code(c: &str) -> bool {
    (16..=256).contains(&c.len())
        && c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A sign-in this window opened, waiting for the browser.
#[derive(Debug, Clone)]
pub struct Waiting {
    tap: Tap,
    tenant: String,
    began: Instant,
}

impl Waiting {
    pub fn new(tap: Tap, tenant: &str, now: Instant) -> Waiting {
        Waiting {
            tap,
            tenant: tenant.to_string(),
            began: now,
        }
    }

    pub fn expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.began) > LIFETIME
    }

    /// The code a link brings back, if it's this sign-in's: planque's own return, this account, this grant, each field once,
    /// within the hour. Any other link is nobody's, and says nothing.
    pub fn code(&self, link: &str, now: Instant) -> Option<String> {
        if self.expired(now) || !is_return(link) {
            return None;
        }
        let url = url::Url::parse(link).ok()?;
        let (mut tenant, mut grant, mut confirm) = (None, None, None);
        for (k, v) in url.query_pairs() {
            let slot = match k.as_ref() {
                "tenant" => &mut tenant,
                "grant" => &mut grant,
                "confirm" => &mut confirm,
                _ => continue,
            };
            if slot.replace(v.into_owned()).is_some() {
                return None;
            }
        }
        (tenant.as_deref() == Some(self.tenant.as_str())
            && grant.as_deref() == Some(self.tap.grant.as_str()))
        .then_some(confirm)
        .flatten()
        .filter(|c| is_code(c))
    }
}

/// A link that came back, held against the one sign-in that waits: its code, and the sign-in taken out, so the same link says
/// nothing a second time. One past its hour is put away, and any other link leaves what waits as it was.
pub fn take<T>(
    away: &mut Option<T>,
    waiting: impl Fn(&T) -> &Waiting,
    link: &str,
    now: Instant,
) -> Option<(T, String)> {
    if away.as_ref().is_some_and(|w| waiting(w).expired(now)) {
        *away = None;
    }
    let code = waiting(away.as_ref()?).code(link, now)?;
    away.take().map(|w| (w, code))
}

/// Whether a link the desktop handed the app is planque's return from an app's sign-in page.
pub fn is_return(link: &str) -> bool {
    url::Url::parse(link).is_ok_and(|u| {
        u.scheme() == "tafs"
            && u.host_str() == Some("planque")
            && u.path() == "/signed-in"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
    })
}

/// What tafs cloud is told once planque took the code, or didn't: `connected` or `listed` as planque says, else that it isn't
/// connected. It's read against planque's record there, so it can claim nothing.
pub fn report_body(status: Option<&str>, session: &str) -> Vec<u8> {
    let result = status
        .filter(|s| matches!(*s, "connected" | "listed"))
        .unwrap_or("not_connected");
    object(&[
        ("result", result),
        ("status", status.unwrap_or_default()),
        ("session", session),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CODE: &str = "Zm9vYmFyYmF6cXV4LV8x";

    fn grant(change: impl Fn(&mut Value)) -> Grant {
        let mut g = json!({"id": "grt_AAAAAAAAAAAAAAA1", "status": "pending", "text": "Gmail", "digest": "sha256:aa", "sign_in_tap": true, "events": [],
            "request": {"agent": "a1", "server": "gmail", "tools": []}});
        change(&mut g);
        let mut g = Grant::read_all(&serde_json::to_vec(&json!({"grants": [g]})).unwrap())
            .unwrap()
            .remove(0);
        g.digest_matches = true;
        g
    }

    fn card(kind: &str, change: impl Fn(&mut Value)) -> Component {
        let mut c = json!({"id": "c1", "type": kind, "grant": "grt_AAAAAAAAAAAAAAA1", "waits": "owner", "service": "Gmail"});
        change(&mut c);
        Component::read(&c).unwrap()
    }

    fn tap() -> Tap {
        Tap {
            grant: "grt_AAAAAAAAAAAAAAA1".into(),
            digest: "sha256:aa".into(),
            app: Some("Gmail".into()),
        }
    }

    /// Attack: a sign-in that would give something by itself is opened with no signature, on this app's own guess.
    #[test]
    fn a_tap_stands_only_where_planques_grant_says_so() {
        // A state planque adds one day, its mark still on: opened again, and not a card with no way on.
        let opened = grant(|g| g["status"] = json!("sign_in_opened"));
        assert_eq!(
            Tap::of(&card("approval", |_| {}), Some(&opened)),
            Some(tap())
        );
        for kind in ["approval", "sign_in"] {
            assert_eq!(
                Tap::of(&card(kind, |_| {}), Some(&grant(|_| {}))),
                Some(tap())
            );
        }
        for (why, g) in [
            ("not said", grant(|g| g["sign_in_tap"] = json!(false))),
            (
                "said another way",
                grant(|g| g["sign_in_tap"] = json!("true")),
            ),
            ("connected", grant(|g| g["status"] = json!("connected"))),
            (
                "tools asked for",
                grant(|g| g["request"]["tools"] = json!([{"tool": "send", "name": "send"}])),
            ),
            (
                "another grant",
                grant(|g| g["id"] = json!("grt_AAAAAAAAAAAAAAA2")),
            ),
        ] {
            assert_eq!(Tap::of(&card("approval", |_| {}), Some(&g)), None, "{why}");
        }
        let mut other = grant(|_| {});
        other.digest_matches = false;
        assert_eq!(Tap::of(&card("approval", |_| {}), Some(&other)), None);
        assert_eq!(Tap::of(&card("approval", |_| {}), None), None);
        // A Card to sign beside it, and one that waits on the app and not on the person.
        for c in [
            card("approval", |c| c["draft"] = json!("d_1")),
            card("approval", |c| c["waits"] = json!("app")),
            card("confirm", |_| {}),
        ] {
            assert_eq!(Tap::of(&c, Some(&grant(|_| {}))), None);
        }
    }

    #[test]
    fn planques_two_steps_name_the_account_the_grant_and_what_was_shown() {
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        let (path, body) = tap().open("t/1");
        assert_eq!(
            path,
            "/v1/accounts/t%2F1/grants/grt_AAAAAAAAAAAAAAA1/sign-in/open"
        );
        assert_eq!(text(body), r#"{"digest":"sha256:aa"}"#);
        let (path, body) = tap().confirm("t_1", CODE);
        assert_eq!(
            path,
            "/v1/accounts/t_1/grants/grt_AAAAAAAAAAAAAAA1/sign-in/confirm"
        );
        assert_eq!(text(body), format!(r#"{{"confirm":"{CODE}"}}"#));
        assert_eq!(
            text(tap().ask_body("s1")),
            r#"{"grant":"grt_AAAAAAAAAAAAAAA1","session":"s1","shown_digest":"sha256:aa"}"#
        );
    }

    /// Attack: tafs cloud's ask is for another request, or for a signature, and a page opens all the same.
    #[test]
    fn only_tafs_clouds_own_tap_for_this_request_opens_it() {
        let ask = |change: &dyn Fn(&mut Value)| {
            let mut v = json!({"outcome": "sign", "ask": {"id": "a1", "step": "connect", "tap": true, "message": "m",
                "planque": {"grant": "grt_AAAAAAAAAAAAAAA1", "body": {"digest": "sha256:aa"}}}});
            change(&mut v);
            Said::read(&serde_json::to_vec(&v).unwrap(), &tap())
        };
        assert_eq!(
            ask(&|_| {}),
            Said::Open {
                ask: Some("a1".into())
            }
        );
        let off: [&dyn Fn(&mut Value); 7] = [
            &|v| v["ask"]["tap"] = json!(false),
            &|v| v["ask"]["tap"] = Value::Null,
            &|v| v["ask"]["step"] = json!("cards"),
            &|v| v["ask"]["planque"]["grant"] = json!("grt_AAAAAAAAAAAAAAA2"),
            &|v| v["ask"]["planque"]["body"]["digest"] = json!("sha256:bb"),
            &|v| v["ask"]["planque"]["body"]["kiff_profile"] = json!({"v": 1}),
            &|v| v["ask"]["id"] = json!(""),
        ];
        for (i, change) in off.iter().enumerate() {
            assert_eq!(ask(change), Said::Signature, "{i}");
        }
        assert_eq!(
            Said::read(br#"{"outcome":"sign_in"}"#, &tap()),
            Said::Open { ask: None }
        );
        assert_eq!(
            Said::read(br#"{"outcome":"answered","note":"Already."}"#, &tap()),
            Said::Settled {
                note: Some("Already.".into())
            }
        );
        assert_eq!(Said::read(b"<html>", &tap()), Said::Signature);
    }

    /// Attack: planque asks for a signature after all, or its answer names something that isn't a web page.
    #[test]
    fn what_planque_answers_opens_a_web_page_or_nothing() {
        let read = |status, v: Value| Opened::read(status, &serde_json::to_vec(&v).unwrap());
        assert_eq!(
            read(
                200,
                json!({"status": "approved", "sign_in_url": "https://accounts.example.com/o?x=1"})
            ),
            Opened::Page("https://accounts.example.com/o?x=1".into())
        );
        for url in [
            "http://accounts.example.com/",
            "file:///etc/passwd",
            "tafs://planque/signed-in",
            "https://me:pw@accounts.example.com/",
            "javascript:alert(1)",
        ] {
            assert_eq!(
                read(200, json!({"sign_in_url": url})),
                Opened::No(None),
                "{url}"
            );
        }
        assert_eq!(
            read(200, json!({"status": "signed_in", "confirm": CODE})),
            Opened::Held(CODE.into())
        );
        assert_eq!(
            read(409, json!({"error": "x", "code": "signature_required"})),
            Opened::Signature
        );
        assert_eq!(
            read(
                409,
                json!({"error": "x", "code": "late", "words": "Too late."})
            ),
            Opened::No(Some("Too late.".into()))
        );
        assert_eq!(
            read(502, json!({"error": "in English, for a log"})),
            Opened::No(None)
        );
        assert_eq!(read(200, json!({"status": "connected"})), Opened::No(None));
        // Found by hand: the app said "Try again" where planque says that it can't help.
        let no = "shop.example doesn't allow tafs to sign in yet, so nothing was connected.";
        assert_eq!(
            read(502, json!({"error": no, "code": "vendor_refused_client"})),
            Opened::No(Some(no.into()))
        );
    }

    /// Attack: the browser is told to open the same link twice, or another account's link comes first and uses up the sign-in.
    #[test]
    fn a_link_back_is_taken_once_and_anothers_leaves_the_sign_in_waiting() {
        let now = Instant::now();
        let link = |tenant: &str| {
            format!(
                "tafs://planque/signed-in?tenant={tenant}&grant={}&confirm={}",
                tap().grant,
                "c".repeat(32)
            )
        };
        let mut away = Some(("Notion", Waiting::new(tap(), "t_1", now)));
        let mut back = |l: &str, at| take(&mut away, |w| &w.1, l, at).map(|(w, c)| (w.0, c));
        assert_eq!(back(&link("t_2"), now), None);
        assert_eq!(back("https://planque/signed-in", now), None);
        assert_eq!(back(&link("t_1"), now), Some(("Notion", "c".repeat(32))));
        assert_eq!(back(&link("t_1"), now), None);
        let mut late = Some(Waiting::new(tap(), "t_1", now));
        let after = now + LIFETIME + std::time::Duration::from_secs(1);
        assert!(take(&mut late, |w| w, &link("t_1"), after).is_none() && late.is_none());
    }

    #[test]
    fn the_log_says_the_status_and_the_code_and_nothing_of_the_person() {
        let body = json!({"error": "me@x.example at https://x.example", "code": "vendor_refused_client", "words": "Not now."});
        assert_eq!(
            why(502, &serde_json::to_vec(&body).unwrap()),
            "502, vendor_refused_client, no page"
        );
        let odd = json!({"sign_in_url": "http://x.example/a?b=c"});
        assert_eq!(
            why(200, &serde_json::to_vec(&odd).unwrap()),
            "200, no code, an address that isn't a web page"
        );
        assert_eq!(why(504, b"<html>"), "504, no code, no page");
    }

    /// Attack: another page, another account's link, or an old one hands this app a code to finish a sign-in with.
    #[test]
    fn only_the_waiting_sign_ins_own_link_brings_a_code() {
        let now = Instant::now();
        let w = Waiting::new(tap(), "t_1", now);
        let ok = format!(
            "tafs://planque/signed-in?tenant=t_1&grant=grt_AAAAAAAAAAAAAAA1&confirm={CODE}"
        );
        assert_eq!(w.code(&ok, now).as_deref(), Some(CODE));
        assert_eq!(w.code(&ok, now + LIFETIME + Duration::from_secs(1)), None);
        for link in [
            format!("tafs://planque/signed-in?tenant=t_2&grant=grt_AAAAAAAAAAAAAAA1&confirm={CODE}"),
            format!("tafs://planque/signed-in?tenant=t_1&grant=grt_AAAAAAAAAAAAAAA2&confirm={CODE}"),
            format!("{ok}&confirm={CODE}"),
            format!("{ok}&grant=grt_AAAAAAAAAAAAAAA1"),
            format!("{ok}#x"),
            format!("https://planque/signed-in?tenant=t_1&grant=grt_AAAAAAAAAAAAAAA1&confirm={CODE}"),
            format!("tafs://planque/other?tenant=t_1&grant=grt_AAAAAAAAAAAAAAA1&confirm={CODE}"),
            format!("tafs://x@planque/signed-in?tenant=t_1&grant=grt_AAAAAAAAAAAAAAA1&confirm={CODE}"),
            "tafs://planque/signed-in?tenant=t_1&grant=grt_AAAAAAAAAAAAAAA1&confirm=a%20b%0Ac%2F..%2Fdefgh".into(),
            "tafs://planque/signed-in?tenant=t_1&grant=grt_AAAAAAAAAAAAAAA1".into(),
            // planque's own page after a sign-in that didn't finish: no code in it.
            "tafs://planque/signed-in".into(),
        ] {
            assert_eq!(w.code(&link, now), None, "{link}");
        }
        assert!(is_return("tafs://planque/signed-in"));
        assert!(!is_return("tafs://doors/whatsapp"));
    }

    #[test]
    fn the_report_says_what_planque_said_and_claims_nothing_more() {
        let text = |s: Option<&str>| String::from_utf8(report_body(s, "s1")).unwrap();
        assert_eq!(
            text(Some("listed")),
            r#"{"result":"listed","session":"s1","status":"listed"}"#
        );
        assert_eq!(
            text(Some("signed_in")),
            r#"{"result":"not_connected","session":"s1","status":"signed_in"}"#
        );
        assert_eq!(text(None), r#"{"result":"not_connected","session":"s1"}"#);
    }
}
