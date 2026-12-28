//! An app that signed a taf out (kiff/tafs `docs/api.md`, Home's `reconnects`): a row in Needs you, one for each taf and app, in tafs
//! cloud's words, and the brief's own `connection` decision. Its button opens the very connection that's out. Two tafs can be signed out
//! of one app, and the app's row names one connection however many there are, so it's never looked for there.

use serde_json::Value;

use crate::browser_ways::shown;
use crate::connect::App;
use crate::connections::{connections_of, Grant};

/// Where Sign in again lands: the connection planque named, the Connect-apps entry it starts from, and the app's name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Place {
    pub grant: Option<String>,
    pub entry: Option<String>,
    pub app: String,
}

/// One of Home's `reconnects`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInAgain {
    /// Stable: the brief decision's own id.
    pub id: String,
    pub place: Place,
    pub title: String,
    pub line: String,
    pub sign_in: String,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().and_then(shown)
}

/// `reconnects`, each read on its own and drawn only whole: its id, its taf, and tafs cloud's title, line and button. Once for each id.
pub fn read_list(items: &Value) -> Vec<SignInAgain> {
    let mut out: Vec<SignInAgain> = Vec::new();
    for i in items.as_array().into_iter().flatten() {
        let read = || {
            i.get("taf").and_then(|t| text(t, "id"))?;
            let w = i.get("words")?;
            Some(SignInAgain {
                id: text(i, "id")?,
                place: Place {
                    grant: text(i, "grant"),
                    entry: text(i, "entry"),
                    app: text(i, "vendor").unwrap_or_default(),
                },
                title: text(w, "title")?,
                line: text(w, "line")?,
                sign_in: text(w, "sign_in")?,
            })
        };
        if let Some(r) = read().filter(|r| !out.iter().any(|o| o.id == r.id)) {
            out.push(r);
        }
    }
    out
}

/// The app that `place` is on: by its own connection first, then by the entry, then by its name. None is none: nothing is guessed.
pub fn app_at<'a>(apps: &'a [App], grants: &[Grant], place: &Place) -> Option<&'a App> {
    let by_grant = place.grant.as_deref().and_then(|id| {
        apps.iter().find(|a| {
            a.grants().contains(&id) || connections_of(a, grants).iter().any(|g| g.id == id)
        })
    });
    by_grant
        .or_else(|| {
            let entry = place.entry.as_deref()?;
            apps.iter().find(|a| a.entries().contains(&entry))
        })
        .or_else(|| {
            apps.iter()
                .find(|a| !place.app.is_empty() && a.vendor == place.app)
        })
}

/// Whether a taf that's still there is signed out of `app`: its own connection is the one to sign in again, and a new one never takes its
/// place. A removed taf's alone starts nothing.
pub fn signed_out(
    app: &App,
    grants: &[Grant],
    removed: &std::collections::BTreeSet<String>,
) -> bool {
    connections_of(app, grants)
        .iter()
        .any(|g| g.needs_reconnect() && !removed.contains(&g.request.agent))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn apps() -> Vec<App> {
        let row = |entry: &str, vendor: &str, state: &str, grant: Option<&str>| {
            let mut v = json!({"entry": entry, "vendor": vendor, "title": vendor, "how": "oauth", "state": state});
            if let Some(g) = grant {
                v["grant"] = g.into();
            }
            v
        };
        let v = json!({"apps": [
            row("gmail", "Gmail", "connected", Some("g9")),
            row("stripe", "Stripe", "needs_reconnect", Some("g1")),
            row("outlook", "Outlook", "available", None),
        ]});
        crate::connect::ConnectApps::read(v.to_string().as_bytes())
            .unwrap()
            .apps
    }

    fn grants(of: &[(&str, &str, &str, &str)]) -> Vec<Grant> {
        let all: Vec<_> = of
            .iter()
            .map(|(id, entry, agent, status)| {
                json!({"id": id, "entry": entry, "status": status, "text": "t", "digest": "d", "events": [],
                       "vendor": entry, "request": {"server": "s", "agent": agent, "tools": []}})
            })
            .collect();
        Grant::read_all(json!({ "grants": all }).to_string().as_bytes()).unwrap()
    }

    /// Attack: a row with half its words, one with no taf, one that comes twice, or a list that isn't one: a button with no words, or
    /// Home not read at all for it.
    #[test]
    fn a_row_is_drawn_whole_once_or_not_at_all() {
        let row = |id: &str| {
            json!({"kind": "reconnect", "id": id, "taf": {"id": "t1", "name": "Unpaid invoices"}, "vendor": "Stripe",
                   "entry": "stripe", "grant": "g2",
                   "words": {"title": "Stripe signed Unpaid invoices out", "line": "It can't read Stripe.", "sign_in": "Sign in again"}})
        };
        let mut wordless = row("b");
        wordless["words"]["sign_in"] = " ".into();
        let mut no_taf = row("c");
        no_taf["taf"] = json!(null);
        let mut unnamed = row("d");
        unnamed.as_object_mut().unwrap().remove("grant");
        let list = read_list(&json!([row("a"), wordless, no_taf, row("a"), unnamed, "x"]));
        assert_eq!(
            list.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["a", "d"]
        );
        assert_eq!(list[0].place.grant.as_deref(), Some("g2"));
        assert_eq!(list[1].place.grant, None);
        assert!(read_list(&json!({"not": "a list"})).is_empty());
        assert!(read_list(&Value::Null).is_empty());
    }

    /// The server's own sample: two tafs signed out of one app are two rows, and the one with no connection named is one too.
    #[test]
    fn the_servers_two_rows_are_both_read() {
        let path = format!(
            "{}/../../shared/contracts/home-reconnects.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let list = read_list(&file["answer"]["reconnects"]);
        let places: Vec<_> = list
            .iter()
            .map(|r| {
                (
                    r.place.grant.as_deref(),
                    r.place.entry.as_deref(),
                    r.place.app.as_str(),
                )
            })
            .collect();
        assert_eq!(
            places,
            [
                (Some("grt_rae0000001"), Some("microsoft-outlook"), "Outlook"),
                (None, Some("microsoft-outlook"), "Outlook"),
            ]
        );
    }

    /// Attack: two tafs are signed out of Stripe. The app's row names the first one's connection, the button was for the second's, and
    /// the tap finds nothing. Met by hand on Android on 28 December.
    #[test]
    fn with_two_tafs_signed_out_each_finds_its_app() {
        let apps = apps();
        let two = grants(&[
            ("g1", "stripe", "agent-1", "needs_reconnect"),
            ("g2", "stripe", "agent-2", "needs_reconnect"),
            ("g9", "gmail", "agent-1", "connected"),
        ]);
        let at = |grant: Option<&str>, entry: Option<&str>, app: &str| {
            app_at(
                &apps,
                &two,
                &Place {
                    grant: grant.map(str::to_string),
                    entry: entry.map(str::to_string),
                    app: app.into(),
                },
            )
            .map(|a| a.vendor.clone())
        };
        for g in ["g1", "g2"] {
            assert_eq!(at(Some(g), None, "").as_deref(), Some("Stripe"), "{g}");
        }
        // With no connection named, or one that planque no longer lists: by its entry, then by its name.
        assert_eq!(at(None, Some("stripe"), "").as_deref(), Some("Stripe"));
        assert_eq!(at(Some("gone"), None, "Stripe").as_deref(), Some("Stripe"));
        assert_eq!(at(Some("gone"), None, "Sage"), None);
        assert_eq!(at(None, None, ""), None);
    }

    /// Attack: "Sign in again" asks which taf it's for and connects anew, beside the connection that's out. Only a taf that's still there
    /// counts: a removed one's connection is nobody's to sign in.
    #[test]
    fn an_app_that_signed_a_living_taf_out_has_its_own_connection_to_sign_in() {
        let apps = apps();
        let stripe = &apps[1];
        let gone: std::collections::BTreeSet<String> = ["agent-2".to_string()].into();
        let none = Default::default();
        let one = grants(&[("g2", "stripe", "agent-2", "needs_reconnect")]);
        assert!(signed_out(stripe, &one, &none));
        assert!(!signed_out(stripe, &one, &gone));
        let fine = grants(&[("g1", "stripe", "agent-1", "connected")]);
        assert!(!signed_out(stripe, &fine, &none));
        assert!(!signed_out(stripe, &[], &none));
    }
}
