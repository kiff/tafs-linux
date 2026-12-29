//! A tafs cloud taf's Setup tab (`TafDetailView.setup(_:)`): tafs cloud's read of it
//! (`GET /v1/tafs/{id}/setup`, `TafsCloud.SetupView`) and what the taf remembers
//! (`GET /v1/tafs/{id}/memory`, `TafsCloud.Note`), each decoded as the iPad's decoders do.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

fn time<'de, D: Deserializer<'de>>(d: D) -> Result<DateTime<Utc>, D::Error> {
    let s = String::deserialize(d)?;
    DateTime::parse_from_rfc3339(&s)
        .map(|t| t.with_timezone(&Utc))
        .map_err(serde::de::Error::custom)
}

/// `WorkflowStep`, every field required but `app` and `grant`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WorkflowStep {
    pub number: i64,
    pub label: String,
    pub words: String,
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub grant: Option<String>,
    pub running: bool,
}

/// `ConnectedAction`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConnectedAction {
    pub name: String,
    pub title: String,
    pub limits: Vec<String>,
    pub steps: Vec<i64>,
    pub step_words: String,
}

/// `ConnectedApp.Stats`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Stats {
    pub calls: i64,
    pub done: i64,
    pub held: i64,
    pub words: String,
    pub complete: bool,
    pub activity_query: String,
}

/// `ConnectedApp`: one of the taf's connected apps, as tafs cloud says it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConnectedApp {
    pub id: String,
    pub name: String,
    pub status: String,
    pub status_words: String,
    pub reconnect: bool,
    pub action_count: i64,
    pub action_words: String,
    pub actions: Vec<ConnectedAction>,
    pub steps: Vec<i64>,
    pub workflow_steps: Vec<WorkflowStep>,
    pub running: bool,
    pub stats: Stats,
    #[serde(default)]
    pub workflow_words: Option<String>,
    /// A browser connection's way, sites, unused offer and Sign in again, each read on its own.
    #[serde(skip)]
    pub browser: crate::browser_ways::Connection,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Workflow {
    pub title: String,
    pub summary: String,
    pub steps: Vec<WorkflowStep>,
    #[serde(default)]
    pub running_step: Option<i64>,
}

/// What the taf remembers, summed up (`SetupView.Memory`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Memory {
    pub count: i64,
    pub title: String,
    #[serde(default)]
    pub latest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Versions {
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub live: Option<i64>,
    pub earlier: i64,
}

/// The taf's own Connect again (`ConnectAgain`), read leniently: one without its connection or
/// words reads as none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConnectAgain {
    pub grant: String,
    pub app: String,
    pub title: String,
    pub words: String,
    pub done_words: String,
}

impl ConnectAgain {
    pub fn usable(&self) -> bool {
        !self.grant.is_empty() && !self.title.is_empty() && !self.words.is_empty()
    }
}

impl<'de> Deserialize<'de> for ConnectAgain {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ConnectAgain, D::Error> {
        let v = Value::deserialize(d)?;
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        Ok(ConnectAgain {
            grant: text("grant"),
            app: text("app"),
            title: text("title"),
            words: text("words"),
            done_words: text("done_words"),
        })
    }
}

/// tafs cloud's Setup read (`SetupView`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SetupView {
    pub connections: Vec<ConnectedApp>,
    pub workflow: Workflow,
    pub memory: Memory,
    pub versions: Versions,
    #[serde(default)]
    pub connections_error: Option<String>,
    #[serde(default)]
    pub card_unit_exceptions: Option<Vec<crate::waits::CardUnitException>>,
    #[serde(default)]
    pub connect_again: Option<ConnectAgain>,
    /// How it uses websites (`browsing`), read on its own: one that can't be read is left out,
    /// never the page.
    #[serde(skip)]
    pub browsing: Option<crate::browser_ways::Browsing>,
}

/// The Setup read; None when it can't be read as the iPad reads it.
pub fn read(body: &[u8]) -> Option<SetupView> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let mut view: SetupView = serde_json::from_value(v.clone()).ok()?;
    view.browsing = crate::browser_ways::read(&v);
    // The connections read whole above, so each row's place is the same in the answer.
    if let Some(rows) = v.get("connections").and_then(Value::as_array) {
        for (app, row) in view.connections.iter_mut().zip(rows) {
            app.browser = crate::browser_ways::Connection::read(row);
        }
    }
    Some(view)
}

/// `setupView`'s path.
pub fn path(taf: &str) -> String {
    format!("/v1/tafs/{}/setup", crate::work::segment(taf))
}

/// A note the taf keeps (`TafsCloud.Note`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Note {
    pub id: String,
    pub path: String,
    pub content: String,
    #[serde(deserialize_with = "time")]
    pub updated_at: DateTime<Utc>,
}

impl Note {
    /// The note's name, from its path: "/customers/acme.md" reads "customers · acme".
    pub fn title(&self) -> String {
        self.path
            .split('/')
            .filter(|p| !p.is_empty())
            .map(|p| p.replace(".md", "").replace('-', " "))
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// The note's line under its text: its name and when it last changed, as a time of day in the app's language and
    /// the account's zone (`updatedAt.shortTime`, as the iPad writes it).
    pub fn byline(&self, language: &str) -> String {
        format!(
            "{} · {}",
            self.title(),
            crate::account_time::short_time(language, &self.updated_at)
        )
    }
}

/// `memory`'s answer, `{"notes": […]}`: every note whole, or none read.
pub fn read_notes(body: &[u8]) -> Option<Vec<Note>> {
    #[derive(Deserialize)]
    struct Answer {
        notes: Vec<Note>,
    }
    serde_json::from_slice::<Answer>(body).ok().map(|a| a.notes)
}

/// `memory(_:all:)`'s path: the latest notes, or all of them.
pub fn memory_path(taf: &str, all: bool) -> String {
    format!(
        "/v1/tafs/{}/memory{}",
        crate::work::segment(taf),
        if all { "?all=true" } else { "" }
    )
}

/// `forget`'s path: one note, `DELETE`d.
pub fn forget_path(taf: &str, note: &str) -> String {
    format!(
        "/v1/tafs/{}/memory/{}",
        crate::work::segment(taf),
        crate::work::segment(note)
    )
}

/// One node of `ConnectedToolsRing` per app: the connection that does the work, with any other
/// sign-in to the same app inside its sheet (`ConnectedToolsRing.Node`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub app: ConnectedApp,
    pub others: Vec<ConnectedApp>,
}

/// `ConnectedToolsRing.nodes`: in tafs cloud's order of each app's first connection; the one shown
/// is the first with actions, else one to sign in again, else the first.
pub fn nodes(apps: &[ConnectedApp]) -> Vec<Node> {
    let mut order: Vec<&str> = Vec::new();
    for a in apps {
        if !order.contains(&a.name.as_str()) {
            order.push(&a.name);
        }
    }
    order
        .into_iter()
        .map(|name| {
            let all: Vec<&ConnectedApp> = apps.iter().filter(|a| a.name == name).collect();
            let main = all
                .iter()
                .find(|a| a.action_count > 0)
                .or_else(|| all.iter().find(|a| a.reconnect))
                .unwrap_or(&all[0]);
            Node {
                app: (*main).clone(),
                others: all
                    .iter()
                    .filter(|a| a.id != main.id)
                    .map(|a| (*a).clone())
                    .collect(),
            }
        })
        .collect()
}

/// `removalPreview`'s path: what goes with the taf, read when Remove is tapped, ending nothing.
pub fn removal_path(taf: &str) -> String {
    format!("/v1/tafs/{}/removal", crate::work::segment(taf))
}

/// `RemovalPreview`: tafs cloud's words, trimmed; none when it sent none, or blank, or another
/// shape.
pub fn removal_words(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let words = v.get("words")?.as_str()?.trim();
    (!words.is_empty()).then(|| words.to_string())
}

/// `AppModel.removeBody`: what always goes, then tafs cloud's words when it sent some.
pub fn remove_body(body: &str, goes: Option<&str>) -> String {
    match goes.filter(|g| !g.is_empty()) {
        Some(g) => format!("{body}\n\n{g}"),
        None => body.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A note's line says when it last changed as the chat's own stamp: the language's digits and this computer's
    /// clock, in the account's zone, never a fixed 24-hour time in Latin digits.
    #[test]
    fn a_note_s_line_says_its_time_in_the_app_s_language() {
        use chrono::TimeZone;
        let at = Utc.with_ymd_and_hms(2026, 11, 15, 14, 5, 0).unwrap();
        let n = Note {
            id: "n1".into(),
            path: "/customers/acme.md".into(),
            content: "Acme pays on the 5th".into(),
            updated_at: at,
        };
        for language in ["en", "fr", "bn", "ne", "ar"] {
            assert_eq!(
                n.byline(language),
                format!(
                    "customers · acme · {}",
                    crate::account_time::short_time(language, &at)
                ),
                "{language}"
            );
        }
        assert!(!n.byline("bn").chars().any(|c| c.is_ascii_digit()));
    }

    #[test]
    fn a_note_s_title_comes_from_its_path() {
        let n = Note {
            id: "n1".into(),
            path: "/customers/acme-corp.md".into(),
            content: "Pays by card".into(),
            updated_at: Utc::now(),
        };
        assert_eq!(n.title(), "customers · acme corp");
        assert!(read_notes(br#"{"notes":[{"id":"n1","path":"/a.md","content":"x"}]}"#).is_none());
        assert_eq!(
            read_notes(
                br#"{"notes":[{"id":"n1","path":"/a.md","content":"x","updated_at":"2026-11-16T09:00:00.120Z"}]}"#
            )
            .unwrap()
            .len(),
            1
        );
        assert_eq!(memory_path("t 1", true), "/v1/tafs/t%201/memory?all=true");
        assert_eq!(forget_path("t", "n/1"), "/v1/tafs/t/memory/n%2F1");
        assert_eq!(path("t"), "/v1/tafs/t/setup");
    }

    #[test]
    fn connect_again_without_its_words_is_none() {
        let a: ConnectAgain =
            serde_json::from_str(r#"{"grant":" g ","title":"T","words":7}"#).unwrap();
        assert_eq!(a.grant, "g");
        assert!(!a.usable());
    }

    /// Each row's browser parts are its own: a second, browser connection carries its sites and
    /// Sign in again, and the first, an app, carries none.
    #[test]
    fn each_connection_reads_its_own_browser_parts() {
        let mut v: serde_json::Value = serde_json::from_str::<serde_json::Value>(include_str!(
            "../../../shared/contracts/taf-setup-connected.json"
        ))
        .unwrap()["answer"]
            .clone();
        let mut browser = v["connections"][0].clone();
        browser["id"] = "grt_cloud".into();
        browser["way"] = "cloud".into();
        browser["way_words"] = serde_json::json!({"title": "Cloud browser", "line": "Works while your computer is off."});
        browser["sites"] = serde_json::json!([{"site": "portal.example"}]);
        browser["site_sign_in"] = serde_json::json!({"title": "Sign in again"});
        v["connections"].as_array_mut().unwrap().push(browser);
        let view = read(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(view.connections.len(), 2);
        assert_eq!(
            view.connections[0].browser,
            crate::browser_ways::Connection::default()
        );
        let b = &view.connections[1].browser;
        assert_eq!(b.way_words.as_ref().unwrap().title, "Cloud browser");
        assert_eq!(b.sites[0].site, "portal.example");
        assert_eq!(b.site_sign_in.as_ref().unwrap().title, "Sign in again");
    }

    #[test]
    fn one_node_per_app() {
        let base: ConnectedApp = serde_json::from_value(
            serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../shared/contracts/taf-setup-connected.json"
            ))
            .unwrap()["answer"]["connections"][0]
                .clone(),
        )
        .unwrap();
        let mut idle = base.clone();
        idle.id = "grt_2".into();
        idle.action_count = 0;
        let mut again = base.clone();
        again.id = "grt_3".into();
        again.action_count = 0;
        again.reconnect = true;
        let mut other = base.clone();
        other.id = "grt_stripe".into();
        other.name = "Stripe".into();
        let n = nodes(&[idle.clone(), other.clone(), again.clone(), base.clone()]);
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].app.id, "grt_gmail", "the one with actions");
        assert_eq!(
            n[0].others
                .iter()
                .map(|a| a.id.as_str())
                .collect::<Vec<_>>(),
            ["grt_2", "grt_3"]
        );
        assert_eq!(n[1].app.id, "grt_stripe");
        let n = nodes(&[idle.clone(), again.clone()]);
        assert_eq!(n[0].app.id, "grt_3", "else one to sign in again");
        assert_eq!(nodes(&[idle]).len(), 1);
    }

    #[test]
    fn what_goes_with_a_removed_taf() {
        assert_eq!(removal_path("t/1"), "/v1/tafs/t%2F1/removal");
        assert_eq!(
            removal_words(br#"{"words":" Qonto goes with it. "}"#).as_deref(),
            Some("Qonto goes with it.")
        );
        assert_eq!(removal_words(br#"{"words":"  "}"#), None);
        assert_eq!(removal_words(br#"{"words":3}"#), None);
        assert_eq!(
            remove_body("Its Cards are revoked.", None),
            "Its Cards are revoked."
        );
        assert_eq!(
            remove_body("Its Cards are revoked.", Some("Qonto goes with it.")),
            "Its Cards are revoked.\n\nQonto goes with it."
        );
    }

    /// The Setup read whole at the pin: each browser connection keeps its own sites, health and
    /// Sign in again on its own row, the taf's browsing reads beside them, and only the
    /// connection nothing uses offers Disconnect.
    #[test]
    fn setups_with_sign_in_health_and_an_unused_connection_read_whole() {
        let answer = |name: &str| -> serde_json::Value {
            serde_json::from_slice::<serde_json::Value>(
                &std::fs::read(format!(
                    "{}/../../shared/contracts/{name}.json",
                    env!("CARGO_MANIFEST_DIR")
                ))
                .unwrap(),
            )
            .unwrap()["answer"]
                .clone()
        };
        let health = answer("taf-setup-sign-in-health");
        let view = read(&serde_json::to_vec(&health).unwrap()).expect("it reads");
        assert_eq!(
            view.connections
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            ["grt_cloud", "grt_chrome"]
        );
        for (app, raw) in view
            .connections
            .iter()
            .zip(health["connections"].as_array().unwrap())
        {
            assert_eq!(app.browser, crate::browser_ways::Connection::read(raw));
            assert_eq!(
                app.browser.sites.len(),
                raw["sites"].as_array().unwrap().len()
            );
            assert_eq!(
                app.browser.site_sign_in.is_some(),
                raw["site_sign_in"].is_object(),
                "{}: Sign in again as tafs cloud sends it",
                app.id
            );
        }
        let cloud = &view.connections[0].browser;
        assert_eq!(
            cloud
                .sites
                .iter()
                .map(|s| s.health.as_ref().map(|h| h.line.as_str()))
                .collect::<Vec<_>>(),
            [
                Some("Needs you by Mon 30 Nov"),
                Some("Stopped working at 06:55"),
                None
            ]
        );
        assert!(view.connections[1]
            .browser
            .sites
            .iter()
            .all(|s| s.health.is_none()));
        let browsing = view.browsing.expect("the taf's browsing");
        assert_eq!(browsing.title, "Cloud browser");
        assert!(browsing.switch.is_some());

        let unused = answer("taf-setup-unused");
        let view = read(&serde_json::to_vec(&unused).unwrap()).expect("it reads");
        assert_eq!(view.connections.len(), 6);
        let offering: Vec<_> = view
            .connections
            .iter()
            .filter(|c| c.browser.unused.is_some())
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(offering, ["g_old"]);
        let offer = view.connections[2].browser.unused.as_ref().unwrap();
        assert_eq!(
            (offer.remove.as_str(), offer.confirm_title.as_str()),
            ("Disconnect", "Disconnect GitHub?")
        );
        assert_eq!(
            offer.confirm_body.as_deref(),
            Some("No version of Rae uses it. You can connect it again later.")
        );
        assert_eq!(view.browsing, None);
    }
}
