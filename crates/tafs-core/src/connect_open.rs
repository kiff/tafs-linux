//! The page that's open in Connect apps, and what becomes of it when what it was drawn from is read again: an act that went, a sign-in
//! finished on the phone, a Chrome unpaired. It follows the last read, and never goes on saying what stood before.

use crate::chrome::Chrome;
use crate::connect::{App, ConnectApps};
use crate::connect_page::CloudSite;

/// An open page, with what it was drawn from.
#[derive(Debug, Clone, PartialEq)]
pub enum Open {
    App(App),
    /// The page to connect an app.
    Connecting(App),
    Sites(Vec<CloudSite>),
    Chrome(Chrome),
}

impl Open {
    /// The app whose row stands as chosen.
    pub fn app(&self) -> Option<&App> {
        match self {
            Open::App(a) | Open::Connecting(a) => Some(a),
            Open::Sites(_) | Open::Chrome(_) => None,
        }
    }
}

/// What was read last. `None` is that it wasn't read, or couldn't be: nothing is concluded from it.
pub struct Last<'a> {
    pub apps: &'a ConnectApps,
    /// The list is a search's, which leaves out what it wasn't asked for.
    pub searched: bool,
    pub chromes: Option<&'a [Chrome]>,
    /// This computer's own read of the connections stands otherwise than when the page was drawn.
    pub moved: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Then {
    Stays,
    Anew(Box<Open>),
    /// What it showed is no more: back to the list.
    Goes,
}

pub fn then(open: &Open, last: &Last) -> Then {
    let app = |was: &App| last.apps.apps.iter().find(|a| a.key() == was.key());
    let anew = |o: Open| Then::Anew(Box::new(o));
    match open {
        Open::App(was) => match app(was) {
            Some(now) if last.moved || now != was => anew(Open::App(now.clone())),
            _ => Then::Stays,
        },
        // What it says after a press stays; once the app is connected, its own page takes the place.
        Open::Connecting(was) => match app(was) {
            Some(now) if now.yours() && !was.yours() => anew(Open::App(now.clone())),
            _ => Then::Stays,
        },
        Open::Sites(was) => match &last.apps.cloud_sites {
            Some(now) if last.moved || now != was => anew(Open::Sites(now.clone())),
            None if !last.searched => Then::Goes,
            _ => Then::Stays,
        },
        Open::Chrome(was) => match last.chromes {
            None if last.moved => anew(Open::Chrome(was.clone())),
            None => Then::Stays,
            Some(all) => match all.iter().find(|c| c.id == was.id) {
                Some(now) if last.moved || now != was => anew(Open::Chrome(now.clone())),
                Some(_) => Then::Stays,
                None => Then::Goes,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::{listed, Listed};
    use serde_json::{json, Value};

    fn apps(connections: Value, sites: Option<Value>) -> ConnectApps {
        let mut v = json!({"apps": [{"entry": "gmail", "name": "Gmail", "state": "connected", "connections": connections}]});
        if let Some(sites) = sites {
            v["cloud_sites"] = sites;
        }
        ConnectApps::read(v.to_string().as_bytes()).unwrap()
    }

    fn one(grant: &str, needs: bool) -> Value {
        json!({"grant": grant, "taf": {"id": format!("t_{grant}"), "name": grant}, "health": {"status": "x", "words": "Working"},
            "needs_you": needs, "route": {"entry": "gmail", "how": "oauth"}})
    }

    fn chromes(connections: Value) -> Vec<Chrome> {
        let body =
            json!({"chromes": [{"chrome_id": "c1", "name": "Work", "connections": connections}]});
        match listed(200, body.to_string().as_bytes()) {
            Some(Listed::Chromes(all, _)) => all,
            _ => panic!("not read"),
        }
    }

    fn last<'a>(apps: &'a ConnectApps, chromes: Option<&'a [Chrome]>) -> Last<'a> {
        Last {
            apps,
            searched: false,
            chromes,
            moved: false,
        }
    }

    /// Attack: a connection that was removed is on the app's page again, or one that's signed in again still asks.
    #[test]
    fn an_apps_page_follows_the_last_read() {
        let before = apps(json!([one("g1", true), one("g2", false)]), None);
        let open = Open::App(before.apps[0].clone());
        assert_eq!(then(&open, &last(&before, None)), Then::Stays);
        let after = apps(json!([one("g1", false)]), None);
        let Then::Anew(now) = then(&open, &last(&after, None)) else {
            panic!("it stays as it was")
        };
        let held = now.app().unwrap().page.connections.clone().unwrap();
        assert_eq!(
            held.iter()
                .map(|c| (c.grant.as_str(), c.needs_you))
                .collect::<Vec<_>>(),
            [("g1", false)]
        );
        // This computer's own read moved alone: it's drawn anew too.
        let moved = Last {
            moved: true,
            ..last(&before, None)
        };
        assert!(matches!(then(&open, &moved), Then::Anew(_)));
        // A search that leaves the app out says nothing of it.
        let none = ConnectApps::default();
        assert_eq!(then(&open, &last(&none, None)), Then::Stays);
    }

    /// Attack: a taf stays on a Chrome's page after Remove access; the page of an unpaired Chrome stays; or a read that failed closes one.
    #[test]
    fn a_chromes_page_follows_the_last_read() {
        let list = apps(json!([]), None);
        let taf = |g: &str| json!({"grant": g, "name": g, "sites": ["a.example"]});
        let before = chromes(json!([taf("g1"), taf("g2")]));
        let open = Open::Chrome(before[0].clone());
        assert_eq!(then(&open, &last(&list, Some(&before))), Then::Stays);
        assert_eq!(then(&open, &last(&list, None)), Then::Stays);
        let after = chromes(json!([taf("g2")]));
        assert_eq!(
            then(&open, &last(&list, Some(&after))),
            Then::Anew(Box::new(Open::Chrome(after[0].clone())))
        );
        assert_eq!(then(&open, &last(&list, Some(&[]))), Then::Goes);
        // Its connections read after it was opened: Remove access comes to it.
        let moved = Last {
            moved: true,
            ..last(&list, None)
        };
        assert!(matches!(then(&open, &moved), Then::Anew(_)));
    }

    /// Attack: a site goes on asking for a sign-in that was made, or a search closes the page.
    #[test]
    fn the_sites_page_follows_the_last_read() {
        let site = |needs: Option<&str>| {
            let mut s = json!({"site": "shop.example", "tafs": [{"grant": "g1", "taf": {"id": "t", "name": "Shopping"}}]});
            if let Some(n) = needs {
                s["needs"] = json!({"n": 1, "words": n});
            }
            json!([s])
        };
        let before = apps(json!([]), Some(site(Some("Shopping needs you to sign in"))));
        let open = Open::Sites(before.cloud_sites.clone().unwrap());
        assert_eq!(then(&open, &last(&before, None)), Then::Stays);
        let after = apps(json!([]), Some(site(None)));
        assert_ne!(after.cloud_sites, before.cloud_sites);
        assert!(matches!(then(&open, &last(&after, None)), Then::Anew(_)));
        let none = apps(json!([]), None);
        assert_eq!(then(&open, &last(&none, None)), Then::Goes);
        let searched = Last {
            searched: true,
            ..last(&none, None)
        };
        assert_eq!(then(&open, &searched), Then::Stays);
    }

    /// Attack: what was said after a press on the connecting page goes with the next read.
    #[test]
    fn the_connecting_page_stays_until_the_app_is_connected() {
        let app = |state: &str| {
            ConnectApps::read(
                json!({"apps": [{"entry": "gh", "name": "GitHub", "state": state}]})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap()
        };
        let before = app("available");
        let open = Open::Connecting(before.apps[0].clone());
        let moved = Last {
            moved: true,
            ..last(&before, None)
        };
        assert_eq!(then(&open, &moved), Then::Stays);
        let after = app("connected");
        assert_eq!(
            then(&open, &last(&after, None)),
            Then::Anew(Box::new(Open::App(after.apps[0].clone())))
        );
    }
}
