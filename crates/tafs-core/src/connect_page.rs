//! Connect apps as it's drawn (`design/connect-apps-mockup`, 28 December): an app's page by taf, those that need their person first, what
//! nobody finished at its end, and the cloud browser's sites, each once. tafs cloud counts, groups and words it; what's read here is drawn
//! in the order it came.

use crate::browser_ways::Health;
use serde_json::Value;

fn said(v: &Value, key: &str) -> Option<String> {
    let s = v.get(key)?.as_str()?.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// Each row that reads, in its order; one that doesn't takes none of the others with it.
fn rows<T>(v: &Value, key: &str, read: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(read).collect())
        .unwrap_or_default()
}

/// A taf by tafs cloud's id and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taf {
    pub id: String,
    pub name: String,
}

impl Taf {
    fn read(v: &Value) -> Option<Taf> {
        Some(Taf {
            id: said(v, "id")?,
            name: said(v, "name")?,
        })
    }
}

/// "2 tafs need you to sign in" (`needs.words`): drawn, and never counted here.
fn needs(v: &Value) -> Option<String> {
    said(v.get("needs")?, "words")
}

/// One of an app's connections, under the taf it's for (`connections[]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub grant: String,
    pub taf: Taf,
    /// The account it works in, as its provider names it.
    pub account: Option<String>,
    /// Where it stands, in planque's words.
    pub health: Option<String>,
    /// The day it was asked for, `2026-12-02`; the app says it in its person's way.
    pub since: Option<chrono::NaiveDate>,
    /// Its person is needed (`needs_you`): only then is it drawn with Sign in again.
    pub needs_you: bool,
    /// Who keeps its sign-in or key, said once for the page.
    pub holder: Option<String>,
}

impl Connection {
    fn read(v: &Value) -> Option<Connection> {
        Some(Connection {
            grant: said(v, "grant")?,
            taf: Taf::read(v.get("taf")?)?,
            account: said(v, "account"),
            health: v.get("health").and_then(|h| said(h, "words")),
            since: said(v, "since").and_then(|d| d.parse().ok()),
            needs_you: v.get("needs_you").and_then(Value::as_bool).unwrap_or(false),
            holder: v.get("route").and_then(|r| said(r, "holder_words")),
        })
    }
}

/// A connection that was asked for and that nobody finished (`unfinished[]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfinished {
    pub grant: String,
    pub taf: Taf,
    pub words: Option<String>,
}

impl Unfinished {
    fn read(v: &Value) -> Option<Unfinished> {
        Some(Unfinished {
            grant: said(v, "grant")?,
            taf: Taf::read(v.get("taf")?)?,
            words: said(v, "words"),
        })
    }
}

/// A connection of the app that no taf of the account keeps (`others[]`): Coach's for a taf never made, or one whose taf is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other {
    pub grant: String,
    /// Who asked for it, by planque's name, where it says one.
    pub used_by: Option<String>,
    pub health: Option<String>,
    pub since: Option<chrono::NaiveDate>,
}

impl Other {
    fn read(v: &Value) -> Option<Other> {
        Some(Other {
            grant: said(v, "grant")?,
            used_by: said(v, "used_by"),
            health: v.get("health").and_then(|h| said(h, "words")),
            since: said(v, "since").and_then(|d| d.parse().ok()),
        })
    }
}

/// What an app's own page holds, and its row's second line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppPage {
    pub needs: Option<String>,
    /// None where tafs cloud sent no list: with no proof of this device it reads no connections, and none isn't "no taf uses it".
    pub connections: Option<Vec<Connection>>,
    pub unfinished: Vec<Unfinished>,
    /// None said by a tafs cloud from before it, or where it couldn't read whose they are: then the app shows what no list names.
    pub others: Vec<Other>,
}

impl AppPage {
    /// Without what this computer knows is over: a list read before the act, or one that couldn't be read since, names it still.
    pub fn without(&self, over: &dyn Fn(&str) -> bool) -> AppPage {
        let mut left = self.clone();
        if let Some(all) = &mut left.connections {
            all.retain(|c| !over(&c.grant));
        }
        left.unfinished.retain(|u| !over(&u.grant));
        left.others.retain(|o| !over(&o.grant));
        left
    }

    pub fn read(app: &Value) -> AppPage {
        AppPage {
            needs: needs(app),
            connections: app
                .get("connections")
                .filter(|c| c.is_array())
                .map(|_| rows(app, "connections", Connection::read)),
            unfinished: rows(app, "unfinished", Unfinished::read),
            others: rows(app, "others", Other::read),
        }
    }

    /// Whether this page already says that connection: a taf's, one that nobody finished, or one that no taf keeps.
    pub fn names(&self, grant: &str) -> bool {
        self.connections.iter().flatten().any(|c| c.grant == grant)
            || self.unfinished.iter().any(|u| u.grant == grant)
            || self.others.iter().any(|o| o.grant == grant)
    }

    /// The same app read on a further page: what this one doesn't name yet comes after its own, and its line stands.
    pub fn take_in(&mut self, other: AppPage) {
        self.needs = self.needs.take().or(other.needs);
        if let Some(more) = other.connections {
            let its = self.connections.get_or_insert_default();
            for c in more {
                if !its.iter().any(|x| x.grant == c.grant) {
                    its.push(c);
                }
            }
        }
        for u in other.unfinished {
            if !self.unfinished.iter().any(|x| x.grant == u.grant) {
                self.unfinished.push(u);
            }
        }
        for o in other.others {
            if !self.others.iter().any(|x| x.grant == o.grant) {
                self.others.push(o);
            }
        }
    }

    /// The connections under their tafs, in the order they came: a taf stands where its first one does, so one that needs its person
    /// stays on top with all of its own. One that nobody finished comes in both lists, and stands under "Not finished" alone.
    pub fn by_taf(&self) -> Vec<(&Taf, Vec<&Connection>)> {
        let mut out: Vec<(&Taf, Vec<&Connection>)> = Vec::new();
        let done = |c: &&Connection| !self.unfinished.iter().any(|u| u.grant == c.grant);
        for c in self.connections.iter().flatten().filter(done) {
            match out.iter_mut().find(|(t, _)| t.id == c.taf.id) {
                Some((_, its)) => its.push(c),
                None => out.push((&c.taf, vec![c])),
            }
        }
        out
    }

    /// Who keeps the sign-ins, each once: how they connect is said for the page and not on every row.
    pub fn holders(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for h in self
            .connections
            .iter()
            .flatten()
            .filter_map(|c| c.holder.as_deref())
        {
            if !out.contains(&h) {
                out.push(h);
            }
        }
        out
    }
}

/// A taf at a site of the cloud browser, with its own sign-in there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteTaf {
    pub taf: Taf,
    pub grant: String,
    /// Only where a check said something: "Not checked" is said nowhere.
    pub health: Option<Health>,
}

/// One site of the cloud browser (`cloud_sites[]`), once, with the tafs behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudSite {
    pub site: String,
    pub tafs: Vec<SiteTaf>,
    pub tafs_words: Option<String>,
    pub needs: Option<String>,
}

impl CloudSite {
    fn read(v: &Value) -> Option<CloudSite> {
        Some(CloudSite {
            site: said(v, "site")?,
            tafs: rows(v, "tafs", |t| {
                Some(SiteTaf {
                    taf: Taf::read(t)?,
                    grant: said(t, "grant")?,
                    health: Health::read(t.get("health")).filter(|h| h.state != "unknown"),
                })
            }),
            tafs_words: said(v, "tafs_words"),
            needs: needs(v),
        })
    }

    /// The tafs that stand under the site with a Sign in again of their own: none where the server says that nobody is needed.
    pub fn signed_out(&self) -> Vec<&SiteTaf> {
        self.tafs
            .iter()
            .filter(|t| {
                self.needs.is_some() && t.health.as_ref().is_some_and(Health::asks_to_sign_in)
            })
            .collect()
    }
}

/// The cloud browser's sites; none where tafs cloud sent no such list: it has none to name, or this device's proof wasn't read, and it
/// doesn't say which.
pub fn cloud_sites(v: &Value) -> Option<Vec<CloudSite>> {
    v.get("cloud_sites")
        .filter(|s| s.is_array())
        .map(|_| rows(v, "cloud_sites", CloudSite::read))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn connection(grant: &str, taf: &str, more: Value) -> Value {
        let mut c = json!({"grant": grant, "taf": {"id": taf, "name": taf.to_uppercase()}, "account": "a@example.test",
            "route": {"entry": "gmail", "how": "oauth", "holder_words": "Composio holds it"},
            "health": {"status": "connected", "words": "Working"}, "since": "2026-12-02"});
        c.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        c
    }

    /// Attack: a connection that no taf keeps is hidden, so nobody can end it; or it stands twice, by the server's list and by this
    /// computer's own; or one that was ended comes back from the list.
    #[test]
    fn a_connection_of_nobodys_is_named_once_and_goes_once_its_over() {
        let page = |grants: &[&str]| {
            AppPage::read(
                &serde_json::json!({"connections": [], "others": grants.iter().map(|g| serde_json::json!({
                "grant": g, "used_by": "Deposit links", "since": "2026-11-21",
                "health": {"status": "pending", "words": "Waiting for your approval"}
            })).collect::<Vec<_>>()}),
            )
        };
        let mut all = page(&["g1", "g2"]);
        assert_eq!(all.others[0].used_by.as_deref(), Some("Deposit links"));
        assert_eq!(
            all.others[0].health.as_deref(),
            Some("Waiting for your approval")
        );
        assert!(all.names("g2") && !all.names("g9"));
        all.take_in(page(&["g2", "g3"]));
        let ids = |p: &AppPage| p.others.iter().map(|o| o.grant.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&all), ["g1", "g2", "g3"]);
        assert_eq!(ids(&all.without(&|g| g == "g1")), ["g2", "g3"]);
        // One with no name still stands, and one with no connection to end doesn't.
        let bare =
            AppPage::read(&serde_json::json!({"others": [{"grant": "g4"}, {"used_by": "x"}]}));
        assert_eq!(ids(&bare), ["g4"]);
        assert!(bare.others[0].used_by.is_none());
        // A tafs cloud from before it says none.
        assert!(AppPage::read(&serde_json::json!({"connections": []}))
            .others
            .is_empty());
    }

    /// Attack: the page sorts by name and the taf that's signed out lies under twenty that work, or one taf's two accounts stand apart.
    #[test]
    fn the_tafs_stand_in_the_servers_order_each_once() {
        let out = json!({"needs_you": true, "health": {"status": "needs_reconnect", "words": "Signed out on 27 Dec"}});
        let p = AppPage::read(
            &json!({"needs": {"n": 1, "words": "ZED needs you to sign in"}, "connections": [
                connection("g3", "zed", out), connection("g1", "amy", json!({})), connection("g4", "zed", json!({})),
            ]}),
        );
        let drawn: Vec<(&str, Vec<&str>)> = p
            .by_taf()
            .into_iter()
            .map(|(t, c)| {
                (
                    t.name.as_str(),
                    c.iter().map(|c| c.grant.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(drawn, [("ZED", vec!["g3", "g4"]), ("AMY", vec!["g1"])]);
        let c = p.connections.as_ref().unwrap();
        assert!(c[0].needs_you && !c[1].needs_you && !c[2].needs_you);
        assert_eq!(c[0].health.as_deref(), Some("Signed out on 27 Dec"));
        assert_eq!(c[0].since.unwrap().to_string(), "2026-12-02");
        assert_eq!(p.needs.as_deref(), Some("ZED needs you to sign in"));
        assert_eq!(p.holders(), ["Composio holds it"]);
    }

    /// Attack: a sign-in that was approved and never finished stands among those that work, and once more under "Not finished".
    #[test]
    fn what_nobody_finished_stands_once() {
        let p = AppPage::read(&json!({
            "connections": [connection("g1", "amy", json!({})), connection("g2", "bo", json!({}))],
            "unfinished": [{"grant": "g2", "taf": {"id": "bo", "name": "BO"}, "words": "Approved, not signed in"}]}));
        let names: Vec<&str> = p.by_taf().iter().map(|(t, _)| t.name.as_str()).collect();
        assert_eq!(names, ["AMY"]);
        assert_eq!(p.unfinished[0].taf.name, "BO");
        // And neither comes once more under the app's other connections.
        assert!(p.names("g1") && p.names("g2") && !p.names("g3"));
    }

    /// Attack: a search's second page names the app once more, and its connections stand twice, or the first page's go.
    #[test]
    fn a_further_page_adds_only_what_it_names_anew() {
        let read = |c: Vec<Value>| AppPage::read(&json!({"connections": c}));
        let mut p = read(vec![connection("g1", "amy", json!({}))]);
        p.take_in(read(vec![
            connection("g1", "amy", json!({})),
            connection("g2", "bo", json!({})),
        ]));
        let grants = |p: &AppPage| -> Vec<String> {
            p.connections
                .iter()
                .flatten()
                .map(|c| c.grant.clone())
                .collect()
        };
        assert_eq!(grants(&p), ["g1", "g2"]);
        p.take_in(AppPage::default());
        assert_eq!(grants(&p), ["g1", "g2"]);
        let mut none = AppPage::default();
        none.take_in(AppPage::default());
        assert_eq!(none.connections, None);
    }

    /// Attack: a list that wasn't sent reads as "no taf uses it", or one row of another shape takes the page away.
    #[test]
    fn no_list_isnt_an_empty_one_and_a_bad_row_goes_alone() {
        assert_eq!(AppPage::read(&json!({})).connections, None);
        assert_eq!(
            AppPage::read(&json!({"connections": "x"})).connections,
            None
        );
        assert_eq!(
            AppPage::read(&json!({"connections": []})).connections,
            Some(vec![])
        );
        let p = AppPage::read(
            &json!({"connections": [{"grant": "g"}, 7, connection("g1", "amy", json!({"since": "soon"}))],
            "unfinished": [{"grant": "g8", "taf": {"id": "t", "name": "Shopping"}, "words": "Waiting for your approval"},
                {"taf": {"id": "t", "name": "Shopping"}}], "needs": {"n": 2}}),
        );
        assert_eq!(p.connections.as_ref().unwrap().len(), 1);
        assert_eq!(p.connections.as_ref().unwrap()[0].since, None);
        assert_eq!(p.unfinished.len(), 1);
        assert_eq!(p.needs, None);
        assert_eq!(cloud_sites(&json!({})), None);
        assert_eq!(cloud_sites(&json!({"cloud_sites": []})), Some(vec![]));
    }

    /// The server's own sample: three sites, one ending soon, one that stopped, each with its taf's own sign-in, and one with
    /// nothing to say of its health, which asks for nothing.
    #[test]
    fn the_servers_sites_are_read_each_once() {
        let path = format!(
            "{}/../../shared/contracts/connect-apps-saved-sign-ins.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let sites = cloud_sites(&file["answer"]).unwrap();
        let drawn: Vec<_> = sites
            .iter()
            .map(|s| {
                (
                    s.site.as_str(),
                    s.needs.as_deref(),
                    s.signed_out()
                        .iter()
                        .map(|t| {
                            (
                                t.taf.name.as_str(),
                                t.health.as_ref().unwrap().line.as_str(),
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let needs = Some("Rae needs you to sign in");
        assert_eq!(
            drawn,
            [
                (
                    "portal.example",
                    needs,
                    vec![("Rae", "Needs you by Mon 30 Nov")]
                ),
                (
                    "shop.example",
                    needs,
                    vec![("Rae", "Stopped working at 06:55")]
                ),
                ("news.example", None, vec![]),
            ]
        );
        // Somebody else manages that taf: its health is there, and this person is asked nothing.
        let mut theirs = sites[1].clone();
        theirs.needs = None;
        assert!(theirs.signed_out().is_empty() && theirs.tafs[0].health.is_some());
        // A check that said nothing says nothing.
        let quiet = json!({"cloud_sites": [{"site": "a.example", "tafs": [{"id": "t", "name": "Rae", "grant": "g",
            "health": {"state": "unknown", "words": {"line": "Not checked"}}}], "tafs_words": "Rae"}]});
        assert_eq!(cloud_sites(&quiet).unwrap()[0].tafs[0].health, None);
    }
}
