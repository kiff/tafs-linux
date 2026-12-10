//! How a taf uses websites (the iPad's `BrowserWays`; docs/api.md, "How a taf uses websites"):
//! the two ways Connect apps lists for the account, and a taf's own way on its setup, with
//! Coach's reason and the other way's button, or the route a site refused in the button's place.
//! Every word is tafs cloud's: the app works out nothing, not which way. Anything not sent whole
//! is left out, never worded here.

use serde_json::Value;

/// One of the two ways, as Connect apps lists them (`ways`): the cloud browser or the owner's
/// Chrome, with tafs cloud's title, line, facts and its state on this account, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Way {
    pub way: String,
    pub title: String,
    pub line: String,
    pub facts: Vec<String>,
    pub status: Option<String>,
    /// `cloud`'s `available`: whether the cloud browser is offered on this account; none when
    /// tafs cloud didn't say, or said it in another shape.
    pub available: Option<bool>,
    /// `chrome`'s `paired`: whether a Chrome is paired. None when tafs cloud couldn't read the
    /// pairing (no grants proof) or is a tafs cloud before it: then no pairing is offered on a guess.
    pub paired: Option<bool>,
    /// Why a way isn't offered on this account, in the person's language (`words.reason`).
    pub reason: Option<String>,
}

impl Way {
    /// The cloud browser isn't offered on this account: tafs cloud's reason, drawn where Connect
    /// would be.
    pub fn not_offered(&self) -> Option<&str> {
        (self.way == "cloud" && self.available == Some(false))
            .then_some(self.reason.as_deref())
            .flatten()
    }

    /// No Chrome is paired yet: the card leads to Account › Chrome.
    pub fn unpaired_chrome(&self) -> bool {
        self.way == "chrome" && self.paired == Some(false)
    }
}

/// The other way's button on a taf's setup: its words, and what it writes in Coach's box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch {
    pub button: String,
    pub ask: String,
}

/// A route a site refused (a captcha, a bot check, an access-denied or empty page): tafs cloud's
/// line, and the sites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub words: String,
    pub sites: Vec<String>,
}

/// How a taf uses websites, on its setup (`browsing`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Browsing {
    pub sites: Vec<String>,
    pub way: String,
    pub title: String,
    pub line: String,
    pub why: Option<String>,
    pub switch: Option<Switch>,
    pub refused: Option<Refused>,
}

/// Whether a sign-in's health line warns: soon in amber, stopped in red, else quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Soon,
    Stopped,
}

/// A saved sign-in's health, as tafs cloud decided it from planque's check (`health`): its state
/// (`signed_in`, `needs_you_soon`, `stopped`, or `unknown` for anything else), its line, and the
/// answer to Why? when sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Health {
    pub state: String,
    pub line: String,
    pub why: Option<String>,
}

impl Health {
    /// The health a site carries; none when it doesn't read (no `words`, or no line), and the row
    /// it's on stays. Its times are never read: tafs cloud's line says them.
    pub fn read(v: Option<&Value>) -> Option<Health> {
        let h = v.filter(|h| h.is_object())?;
        let words = h.get("words").filter(|w| w.is_object());
        let line = text(words, "line")?;
        let state = h
            .get("state")
            .and_then(Value::as_str)
            .filter(|s| matches!(*s, "signed_in" | "needs_you_soon" | "stopped" | "unknown"))
            .unwrap_or("unknown")
            .to_string();
        Some(Health {
            state,
            line,
            why: text(words, "why"),
        })
    }

    pub fn tone(&self) -> Tone {
        match self.state.as_str() {
            "needs_you_soon" => Tone::Soon,
            "stopped" => Tone::Stopped,
            _ => Tone::Plain,
        }
    }

    /// Sign in again is drawn in the accent when the sign-in needs the owner, soon or now.
    pub fn asks_to_sign_in(&self) -> bool {
        matches!(self.state.as_str(), "needs_you_soon" | "stopped")
    }
}

/// One saved sign-in on a `cloud` connection, as Connect apps lists them (`saved_sign_ins`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedSignIn {
    pub grant: String,
    pub site: String,
    pub used_by: Vec<String>,
    pub used_by_words: Option<String>,
    pub health: Option<Health>,
    /// Sign in again's title, when tafs cloud offers it.
    pub sign_in: Option<String>,
}

impl SavedSignIn {
    pub fn id(&self) -> String {
        format!("{}|{}", self.grant, self.site)
    }

    pub fn initials(&self) -> String {
        initials(&self.site)
    }

    /// The health line, then who uses it, joined by " · "; either alone; with neither, none.
    pub fn status_line(&self) -> Option<String> {
        match (
            self.health.as_ref().map(|h| h.line.as_str()),
            self.used_by_words.as_deref(),
        ) {
            (Some(line), Some(used)) => Some(format!("{line} · {used}")),
            (Some(line), None) => Some(line.to_string()),
            (None, Some(used)) => Some(used.to_string()),
            (None, None) => None,
        }
    }
}

/// A way's title and line on a taf's connection (`way_words`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayWords {
    pub title: String,
    pub line: String,
}

/// One site of a `cloud` connection in a taf's setup (`sites[]`), with its sign-in's health.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupSite {
    pub site: String,
    pub health: Option<Health>,
}

/// A connection no version of the taf uses and nothing waits on (`unused`): tafs cloud's line,
/// its Disconnect button and the confirmation's title and body. All or nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unused {
    pub words: String,
    pub remove: String,
    pub confirm_title: String,
    pub confirm_body: Option<String>,
}

/// Sign in again on a connected browser connection (`site_sign_in`), in tafs cloud's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteSignIn {
    pub title: String,
    pub words: Option<String>,
}

/// A taf's browser connection, as its setup row says it: each part read on its own, so one that
/// doesn't read is none on that row, never the setup.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Connection {
    /// The way's words, when its way is one this app knows.
    pub way_words: Option<WayWords>,
    pub sites: Vec<SetupSite>,
    pub unused: Option<Unused>,
    pub site_sign_in: Option<SiteSignIn>,
}

impl Connection {
    pub fn read(c: &Value) -> Connection {
        let way_words = text(Some(c), "way").filter(|w| known(w)).and_then(|_| {
            let words = c.get("way_words");
            Some(WayWords {
                title: text(words, "title")?,
                line: text(words, "line")?,
            })
        });
        let sites = c
            .get("sites")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|s| {
                        Some(SetupSite {
                            site: text(Some(s), "site")?,
                            health: Health::read(s.get("health")),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let unused = c.get("unused").filter(|u| u.is_object()).and_then(|u| {
            // The iPad decodes `confirm` as `{title: String?, body: String?}`: one there that
            // isn't text (or null) makes no confirmation, so no offer.
            let confirm = u
                .get("confirm")
                .filter(|c| c.is_object() && text_or_none(c, "title") && text_or_none(c, "body"));
            Some(Unused {
                words: text(Some(u), "words")?,
                remove: text(Some(u), "remove")?,
                confirm_title: text(confirm, "title")?,
                confirm_body: text(confirm, "body"),
            })
        });
        let site_sign_in = c
            .get("site_sign_in")
            .filter(|a| a.is_object())
            .and_then(|a| {
                Some(SiteSignIn {
                    title: text(Some(a), "title")?,
                    words: text(Some(a), "words"),
                })
            });
        Connection {
            way_words,
            sites,
            unused,
            site_sign_in,
        }
    }
}

fn text_or_none(o: &Value, key: &str) -> bool {
    matches!(
        o.get(key),
        None | Some(Value::Null) | Some(Value::String(_))
    )
}

/// A site's tile: the first letters of its name's first two words ("supplier-portal.example" is
/// "SP"), or its first two letters ("books.example" is "BO"), upper-cased, as the iPad's.
pub fn initials(site: &str) -> String {
    // Swift's split drops empty parts: ".example" names "example".
    let name = site.split('.').find(|s| !s.is_empty()).unwrap_or(site);
    let words: Vec<&str> = name.split(['-', '_']).filter(|w| !w.is_empty()).collect();
    let letters: String = if words.len() > 1 {
        words
            .iter()
            .take(2)
            .filter_map(|w| w.chars().next())
            .collect()
    } else {
        name.chars().take(2).collect()
    };
    letters.to_uppercase()
}

/// Where Connect apps' saved sign-ins go in Browsers: under the cloud browser's way, the one way
/// whose connections sign in to sites (`savedSignIns` lists only `cloud` connections). The way's
/// index; none when tafs cloud sent no cloud way, and then they go after the ways, never dropped.
pub fn sign_ins_after(ways: &[Way]) -> Option<usize> {
    ways.iter().position(|w| w.way == "cloud")
}

/// Connect apps' `saved_sign_ins`: each read on its own, and none without its connection and
/// site. `used_by` is read whole, as the iPad decodes it: one name that isn't text lists none.
pub fn saved_sign_ins(answer: &Value) -> Vec<SavedSignIn> {
    let Some(list) = answer.get("saved_sign_ins").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|s| {
            let used_by = texts(Some(s), "used_by");
            // `sign_in` read as `{title: String?}`: a title there that isn't text is none.
            let sign_in = s
                .get("sign_in")
                .filter(|a| a.is_object() && text_or_none(a, "title"))
                .and_then(|a| text(Some(a), "title"));
            Some(SavedSignIn {
                grant: text(Some(s), "grant")?,
                site: text(Some(s), "site")?,
                used_by,
                used_by_words: text(Some(s), "used_by_words"),
                health: Health::read(s.get("health")),
                sign_in,
            })
        })
        .collect()
}

/// Whether the app knows this way. A way it doesn't know is left out, never guessed.
pub fn known(way: &str) -> bool {
    matches!(way, "cloud" | "chrome")
}

/// The characters that set a text's direction: taken out of tafs cloud's words, so a name can't
/// turn a line around.
fn direction_mark(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Text as tafs cloud sent it, direction characters taken out; none when it's blank.
pub fn shown(s: &str) -> Option<String> {
    let kept: String = s.chars().filter(|c| !direction_mark(*c)).collect();
    (!kept.trim().is_empty()).then_some(kept)
}

fn text(v: Option<&Value>, key: &str) -> Option<String> {
    v?.get(key)?.as_str().and_then(shown)
}

/// A list of text read whole, as the iPad decodes `[String]`: one entry that isn't text lists
/// none. Blank entries are left out.
fn texts(v: Option<&Value>, key: &str) -> Vec<String> {
    match v.and_then(|v| v.get(key)).and_then(Value::as_array) {
        Some(a) if a.iter().all(Value::is_string) => a
            .iter()
            .filter_map(Value::as_str)
            .filter_map(shown)
            .collect(),
        _ => Vec::new(),
    }
}

/// Connect apps' `ways`: each read on its own, only the two this app knows, and none without its
/// title and line. A page whose `ways` can't be read lists none, never fails.
pub fn ways(answer: &Value) -> Vec<Way> {
    let Some(list) = answer.get("ways").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|w| {
            let way = text(Some(w), "way").filter(|w| known(w))?;
            let words = w.get("words");
            Some(Way {
                way,
                title: text(words, "title")?,
                line: text(words, "line")?,
                facts: texts(words, "facts"),
                status: text(words, "status"),
                available: w.get("available").and_then(Value::as_bool),
                paired: w.get("paired").and_then(Value::as_bool),
                reason: text(words, "reason"),
            })
        })
        .collect()
}

/// The taf's setup's `browsing`; none when it isn't there, names no way this app knows, or has no
/// way words. A refusal in any shape, even one with no words to draw, means no switch: it fails
/// closed.
pub fn read(setup: &Value) -> Option<Browsing> {
    let b = setup.get("browsing").filter(|b| b.is_object())?;
    let way = text(Some(b), "way").filter(|w| known(w))?;
    let words = b.get("way_words");
    let (title, line) = (text(words, "title")?, text(words, "line")?);
    let sent = b.get("refused").filter(|r| !r.is_null());
    let refused = sent.and_then(|r| {
        Some(Refused {
            words: text(Some(r), "words")?,
            sites: texts(Some(r), "sites"),
        })
    });
    let switch = match sent {
        Some(_) => None,
        None => b.get("switch").and_then(|s| {
            Some(Switch {
                button: text(s.get("words"), "button")?,
                ask: text(Some(s), "ask")?,
            })
        }),
    };
    Some(Browsing {
        sites: texts(Some(b), "sites"),
        way,
        title,
        line,
        why: text(Some(b), "why"),
        switch,
        refused,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn setup(browsing: Value) -> Option<Browsing> {
        read(&json!({ "browsing": browsing }))
    }

    fn way() -> Value {
        json!({
            "sites": ["portal.example.com"],
            "way": "cloud",
            "way_words": {"title": "Cloud browser", "line": "Works while your computer is off."},
            "why": "Coach chose the cloud browser: it runs at night."
        })
    }

    fn with(mut v: Value, key: &str, value: Value) -> Value {
        v[key] = value;
        v
    }

    fn switch() -> Value {
        json!({"words": {"button": "Use my Chrome instead"}, "ask": "Switch this taf to my Chrome."})
    }

    fn refused() -> Value {
        json!({"words": "portal.example.com refused the cloud browser.", "sites": ["portal.example.com"]})
    }

    #[test]
    fn connect_apps_lists_the_two_ways_in_tafs_clouds_words() {
        let v: Value = serde_json::from_slice(
            &std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../shared/contracts/connect-apps.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let ways = ways(&v["answer"]);
        assert_eq!(
            ways.iter().map(|w| w.way.as_str()).collect::<Vec<_>>(),
            ["cloud", "chrome"]
        );
        assert_eq!(ways[0].title, "Cloud browser");
        assert_eq!(ways[0].line, "Works while your computer is off.");
        assert_eq!((ways[0].facts.len(), ways[0].status.clone()), (2, None));
    }

    #[test]
    fn a_way_this_app_doesnt_know_or_without_its_words_is_left_out() {
        let ways = ways(&json!({"ways": [
            {"way": "robot", "words": {"title": "Robot", "line": "New."}},
            {"way": "cloud", "words": {"title": "Cloud browser"}},
            {"way": "chrome", "words": {"title": "Chrome extension", "line": "In your Chrome.",
                "facts": ["One", 2, ""], "status": "2 sign-ins saved"}}
        ]}));
        assert_eq!(ways.len(), 1);
        assert_eq!(ways[0].status.as_deref(), Some("2 sign-ins saved"));
        // Read whole, as the iPad reads `[String]`: one fact that isn't text lists none.
        assert!(ways[0].facts.is_empty());
        let all_text = super::ways(&json!({"ways": [
            {"way": "chrome", "words": {"title": "Chrome extension", "line": "In your Chrome.",
                "facts": ["One", "", "Two"]}}
        ]}));
        assert_eq!(all_text[0].facts, ["One", "Two"]);
        assert!(super::ways(&json!({"ways": "cloud"})).is_empty());
    }

    #[test]
    fn a_setup_with_its_way_and_a_switch_offers_the_switch() {
        let b = setup(with(way(), "switch", switch())).unwrap();
        assert_eq!(
            (b.way.as_str(), b.title.as_str(), b.line.as_str()),
            (
                "cloud",
                "Cloud browser",
                "Works while your computer is off."
            )
        );
        assert_eq!(b.sites, ["portal.example.com"]);
        assert_eq!(
            b.why.as_deref(),
            Some("Coach chose the cloud browser: it runs at night.")
        );
        assert_eq!(
            b.switch,
            Some(Switch {
                button: "Use my Chrome instead".into(),
                ask: "Switch this taf to my Chrome.".into()
            })
        );
        assert_eq!(b.refused, None);
    }

    #[test]
    fn a_refused_route_shows_tafs_clouds_line_and_no_switch() {
        let b = setup(with(with(way(), "switch", switch()), "refused", refused())).unwrap();
        let r = b.refused.unwrap();
        assert_eq!(r.words, "portal.example.com refused the cloud browser.");
        assert_eq!(r.sites, ["portal.example.com"]);
        assert_eq!(b.switch, None);
    }

    #[test]
    fn a_refusal_in_any_shape_fails_closed_even_with_no_words_to_draw() {
        for r in [
            json!({}),
            json!({"words": ""}),
            json!("refused"),
            json!(true),
        ] {
            let b = setup(with(with(way(), "switch", switch()), "refused", r.clone())).unwrap();
            assert_eq!((b.refused, b.switch), (None, None), "{r}");
        }
        let b = setup(with(
            with(way(), "switch", switch()),
            "refused",
            Value::Null,
        ))
        .unwrap();
        assert!(b.switch.is_some());
    }

    #[test]
    fn a_setup_with_no_way_this_app_knows_or_no_way_words_shows_nothing() {
        for b in [
            json!({"way": "robot", "way_words": {"title": "Robot", "line": "New."}}),
            json!({"way": "cloud", "way_words": {"title": "Cloud browser"}}),
            json!({"way": "cloud"}),
            json!("cloud"),
        ] {
            assert_eq!(setup(b.clone()), None, "{b}");
        }
        assert_eq!(read(&json!({})), None);
    }

    #[test]
    fn direction_marks_are_taken_out_of_tafs_clouds_words() {
        let b = setup(json!({"way": "chrome",
            "way_words": {"title": "\u{202E}Chrome", "line": "In your Chrome.\u{2069}"}}))
        .unwrap();
        assert_eq!(
            (b.title.as_str(), b.line.as_str()),
            ("Chrome", "In your Chrome.")
        );
        assert_eq!(shown("\u{2066}\u{2069}"), None);
    }

    #[test]
    fn connect_apps_reads_each_saved_sign_in_on_its_own() {
        let list = saved_sign_ins(&json!({"saved_sign_ins": [
            {"grant": "grt_1", "site": "supplier-portal.example", "used_by": ["Month end"],
             "used_by_words": "used by Month end",
             "health": {"state": "needs_you_soon", "words": {"line": "Needs you by Tue 2 Dec",
                 "why": "The site set your saved sign-in to end on 2 Dec."}},
             "sign_in": {"title": "Sign in again", "words": "Sign in to the site yourself."}},
            {"grant": "grt_1", "site": "books.example",
             "health": {"state": "mystery", "words": {"line": "Not checked"}}},
            {"grant": "grt_2", "site": "shop.example", "health": {"state": "stopped"}},
            {"site": "no-grant.example"},
            {"grant": "grt_3", "site": 7},
            {"grant": "grt_4", "site": "  "}
        ]}));
        assert_eq!(
            list.iter().map(|s| s.site.as_str()).collect::<Vec<_>>(),
            ["supplier-portal.example", "books.example", "shop.example"]
        );
        let soon = &list[0];
        assert_eq!(
            (soon.id(), soon.initials(), soon.sign_in.as_deref()),
            (
                "grt_1|supplier-portal.example".into(),
                "SP".into(),
                Some("Sign in again")
            )
        );
        let health = soon.health.as_ref().unwrap();
        assert_eq!(
            (health.tone(), health.asks_to_sign_in()),
            (Tone::Soon, true)
        );
        assert_eq!(
            soon.status_line().as_deref(),
            Some("Needs you by Tue 2 Dec · used by Month end")
        );
        // A state this app doesn't know reads as unknown, which warns of nothing.
        let books = list[1].health.as_ref().unwrap();
        assert_eq!(
            (books.state.as_str(), books.tone()),
            ("unknown", Tone::Plain)
        );
        assert_eq!(list[1].initials(), "BO");
        // Health with no words is none: the site stays, with nothing said about its sign-in.
        assert_eq!(
            (list[2].health.clone(), list[2].status_line()),
            (None, None)
        );
        assert!(saved_sign_ins(&json!({"apps": []})).is_empty());
        assert!(saved_sign_ins(&json!({"saved_sign_ins": {"not": "a list"}})).is_empty());
    }

    #[test]
    fn health_without_its_line_is_none_and_an_unknown_state_is_unknown() {
        for h in [
            json!({"state": "stopped"}),
            json!({"state": "stopped", "words": "Stopped"}),
            json!({"state": "stopped", "words": {"line": "  "}}),
            json!({"state": "stopped", "words": {"line": "\u{202E} \u{2066}"}}),
            json!("stopped"),
        ] {
            assert_eq!(Health::read(Some(&h)), None, "{h}");
        }
        for (state, tone, asks) in [
            (json!("needs_you_soon"), Tone::Soon, true),
            (json!("stopped"), Tone::Stopped, true),
            (json!("signed_in"), Tone::Plain, false),
            (json!(7), Tone::Plain, false),
            (json!("urgent"), Tone::Plain, false),
        ] {
            let h = Health::read(Some(
                &json!({"state": state, "words": {"line": "l", "why": " "}}),
            ))
            .unwrap();
            assert_eq!((h.tone(), h.asks_to_sign_in(), h.why), (tone, asks, None));
        }
    }

    #[test]
    fn used_by_and_sign_in_read_whole_as_the_ipad_reads_them() {
        let one = |extra: Value| {
            let mut s = json!({"grant": "g", "site": "s.example"});
            for (k, v) in extra.as_object().unwrap() {
                s[k] = v.clone();
            }
            saved_sign_ins(&json!({ "saved_sign_ins": [s] })).remove(0)
        };
        assert!(one(json!({"used_by": ["A", 3]})).used_by.is_empty());
        assert_eq!(
            one(json!({"used_by": ["A", "  ", "B"]})).used_by,
            ["A", "B"]
        );
        assert_eq!(one(json!({"sign_in": {"title": 3}})).sign_in, None);
        assert_eq!(one(json!({"sign_in": "Sign in again"})).sign_in, None);
        assert_eq!(
            one(json!({"sign_in": {"words": "No title."}})).sign_in,
            None
        );
        // The names alone are never drawn: tafs cloud's words say them.
        assert_eq!(one(json!({"used_by": ["A"]})).status_line(), None);
    }

    #[test]
    fn a_sites_tile_is_its_first_two_letters() {
        for (site, tile) in [
            ("supplier-portal.example", "SP"),
            ("books.example", "BO"),
            ("my_books.example.com", "MB"),
            ("a--b.example", "AB"),
            (".example", "EX"),
            ("x", "X"),
            ("éclair.example", "ÉC"),
        ] {
            assert_eq!(initials(site), tile, "{site}");
        }
    }

    #[test]
    fn a_browser_connection_reads_its_way_sites_offer_and_sign_in() {
        let c = Connection::read(&json!({
            "way": "cloud",
            "way_words": {"title": "Cloud browser", "line": "Works while your computer is off."},
            "sites": [
                {"site": "portal.example", "health": {"state": "stopped",
                    "words": {"line": "Stopped working at 07:55", "why": "The site asked to sign in again."}}},
                {"health": {"state": "signed_in", "words": {"line": "x"}}},
                {"site": "books.example", "health": {"state": "signed_in"}}
            ],
            "unused": {"words": "No version of Month end uses this connection.", "remove": "Disconnect",
                "confirm": {"title": "Disconnect it?", "body": "Its sign-in ends here."}},
            "site_sign_in": {"title": "Sign in again", "words": "Sign in to the site yourself."}
        }));
        assert_eq!(
            c.way_words,
            Some(WayWords {
                title: "Cloud browser".into(),
                line: "Works while your computer is off.".into()
            })
        );
        assert_eq!(
            c.sites.iter().map(|s| s.site.as_str()).collect::<Vec<_>>(),
            ["portal.example", "books.example"]
        );
        assert_eq!(c.sites[0].health.as_ref().unwrap().tone(), Tone::Stopped);
        assert_eq!(c.sites[1].health, None);
        assert_eq!(
            c.unused,
            Some(Unused {
                words: "No version of Month end uses this connection.".into(),
                remove: "Disconnect".into(),
                confirm_title: "Disconnect it?".into(),
                confirm_body: Some("Its sign-in ends here.".into()),
            })
        );
        assert_eq!(
            c.site_sign_in,
            Some(SiteSignIn {
                title: "Sign in again".into(),
                words: Some("Sign in to the site yourself.".into())
            })
        );
    }

    #[test]
    fn an_unused_offer_without_every_word_or_a_field_that_doesnt_read_is_none() {
        for u in [
            json!({"words": "w", "remove": "Disconnect"}),
            json!({"words": "w", "remove": "Disconnect", "confirm": {"body": "No title."}}),
            json!({"words": "w", "remove": "Disconnect", "confirm": {"title": "t", "body": 3}}),
            json!({"words": "w", "remove": " ", "confirm": {"title": "t"}}),
            json!({"remove": "Disconnect", "confirm": {"title": "t"}}),
            json!("unused"),
        ] {
            assert_eq!(
                Connection::read(&json!({ "unused": u })).unused,
                None,
                "{u}"
            );
        }
        let kept = Connection::read(&json!({"unused": {"words": "w", "remove": "Disconnect",
            "confirm": {"title": "t", "body": null}}}));
        assert_eq!(kept.unused.unwrap().confirm_body, None);
        // A way this app doesn't know shows no way, but its sites and Sign in again still read.
        let tablet = Connection::read(
            &json!({"way": "tablet", "way_words": {"title": "t", "line": "l"},
            "sites": [{"site": "portal.example"}], "site_sign_in": {"title": "Sign in again"}}),
        );
        assert_eq!(tablet.way_words, None);
        assert_eq!(tablet.sites.len(), 1);
        assert_eq!(tablet.site_sign_in.unwrap().words, None);
        assert_eq!(
            Connection::read(&json!({"way": 7, "sites": {"site": "x"}})),
            Connection::default()
        );
    }

    /// A contract at the pin (`shared/contracts`), its `answer`.
    fn contract(name: &str) -> Value {
        let path = format!(
            "{}/../../shared/contracts/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        v["answer"].clone()
    }

    /// The text a contract sends at `key`, as this app shows it.
    fn sent(v: &Value, key: &str) -> Option<String> {
        v.get(key).and_then(Value::as_str).and_then(shown)
    }

    #[test]
    fn saved_sign_ins_go_under_the_cloud_browser_wherever_it_is() {
        let answer = contract("connect-apps-saved-sign-ins");
        let listed = ways(&answer);
        let cloud = listed.iter().position(|w| w.way == "cloud").unwrap();
        assert_eq!(sign_ins_after(&listed), Some(cloud));
        // tafs cloud's order, whichever comes first.
        let turned: Vec<Way> = listed.iter().rev().cloned().collect();
        assert_eq!(sign_ins_after(&turned), Some(listed.len() - 1 - cloud));
        // No cloud way sent: after the ways, never dropped.
        let chrome: Vec<Way> = listed.into_iter().filter(|w| w.way != "cloud").collect();
        assert_eq!(sign_ins_after(&chrome), None);
        assert_eq!(sign_ins_after(&[]), None);
    }

    #[test]
    fn connect_apps_reads_the_saved_sign_ins_tafs_cloud_sends() {
        let answer = contract("connect-apps-saved-sign-ins");
        let raw = answer["saved_sign_ins"].as_array().unwrap();
        let list = saved_sign_ins(&answer);
        assert_eq!(
            list.len(),
            raw.len(),
            "every saved sign-in at the pin reads"
        );
        assert_eq!(
            list.iter().map(|s| s.id()).collect::<Vec<_>>(),
            ["grt_cloud|portal.example", "grt_cloud|shop.example"]
        );
        for (s, r) in list.iter().zip(raw) {
            assert_eq!(Some(s.grant.clone()), sent(r, "grant"));
            assert_eq!(Some(s.site.clone()), sent(r, "site"));
            assert_eq!(s.used_by, ["Rae"]);
            assert_eq!(s.used_by_words, sent(r, "used_by_words"));
            assert_eq!(s.sign_in, sent(&r["sign_in"], "title"));
            assert_eq!(s.sign_in.as_deref(), Some("Sign in to a site"));
            let h = s.health.as_ref().expect("its health reads");
            assert_eq!(Some(h.state.clone()), sent(&r["health"], "state"));
            assert_eq!(Some(h.line.clone()), sent(&r["health"]["words"], "line"));
            assert_eq!(h.why, sent(&r["health"]["words"], "why"));
            assert!(h.asks_to_sign_in());
            assert_eq!(
                s.status_line(),
                Some(format!(
                    "{} · {}",
                    h.line,
                    s.used_by_words.as_ref().unwrap()
                ))
            );
        }
        let (soon, stopped) = (&list[0], &list[1]);
        let (soon_h, stopped_h) = (
            soon.health.as_ref().unwrap(),
            stopped.health.as_ref().unwrap(),
        );
        assert_eq!(
            (soon_h.state.as_str(), soon_h.tone(), soon_h.line.as_str()),
            ("needs_you_soon", Tone::Soon, "Needs you by Mon 30 Nov")
        );
        assert_eq!(
            (
                stopped_h.state.as_str(),
                stopped_h.tone(),
                stopped_h.line.as_str()
            ),
            ("stopped", Tone::Stopped, "Stopped working at 06:55")
        );
        assert_eq!(
            soon.status_line().as_deref(),
            Some("Needs you by Mon 30 Nov · used by Rae")
        );
        assert_eq!(
            (soon.initials(), stopped.initials()),
            ("PO".into(), "SH".into())
        );
        // The two ways above them read as Connect apps lists them, the owner's Chrome with its
        // state on this account.
        let ways = ways(&answer);
        assert_eq!(
            ways.iter()
                .map(|w| (w.way.as_str(), w.title.as_str()))
                .collect::<Vec<_>>(),
            [("cloud", "Cloud browser"), ("chrome", "Chrome extension")]
        );
        assert_eq!(ways[1].status, sent(&answer["ways"][1]["words"], "status"));
        assert_eq!(ways[1].status.as_deref(), Some("Paired with Work laptop"));
    }

    #[test]
    fn a_setups_browser_connections_read_their_sites_health_and_sign_in() {
        let answer = contract("taf-setup-sign-in-health");
        let raw = answer["connections"].as_array().unwrap();
        let by_id = |id: &str| raw.iter().find(|c| c["id"] == id).unwrap();
        let (cloud_raw, chrome_raw) = (by_id("grt_cloud"), by_id("grt_chrome"));

        let cloud = Connection::read(cloud_raw);
        assert_eq!(
            cloud.way_words,
            Some(WayWords {
                title: "Cloud browser".into(),
                line: "Works while your computer is off.".into()
            })
        );
        assert_eq!(
            cloud
                .sites
                .iter()
                .map(|s| (
                    s.site.as_str(),
                    s.health.as_ref().map(|h| (h.state.as_str(), h.tone()))
                ))
                .collect::<Vec<_>>(),
            [
                ("portal.example", Some(("needs_you_soon", Tone::Soon))),
                ("shop.example", Some(("stopped", Tone::Stopped)))
            ]
        );
        for (site, r) in cloud
            .sites
            .iter()
            .zip(cloud_raw["sites"].as_array().unwrap())
        {
            let h = site.health.as_ref().unwrap();
            assert_eq!(Some(h.line.clone()), sent(&r["health"]["words"], "line"));
            assert_eq!(h.why, sent(&r["health"]["words"], "why"));
            assert!(h.why.is_some());
        }
        assert_eq!(cloud.unused, None);
        let sign_in = cloud
            .site_sign_in
            .as_ref()
            .expect("a cloud connection offers it");
        assert_eq!(sign_in.title, "Sign in to a site");
        assert_eq!(sign_in.words, sent(&cloud_raw["site_sign_in"], "words"));

        // The owner's Chrome: its sites carry no health. Sign in again is whatever tafs cloud
        // sends for it, there or not.
        let chrome = Connection::read(chrome_raw);
        assert_eq!(
            chrome.way_words.as_ref().map(|w| w.title.as_str()),
            Some("Chrome extension")
        );
        assert_eq!(
            chrome
                .sites
                .iter()
                .map(|s| (s.site.as_str(), s.health.clone()))
                .collect::<Vec<_>>(),
            [("portal.example", None), ("shop.example", None)]
        );
        let sent_sign_in = chrome_raw.get("site_sign_in").filter(|a| a.is_object());
        assert_eq!(
            chrome.site_sign_in.as_ref().map(|s| s.title.clone()),
            sent_sign_in.and_then(|a| sent(a, "title"))
        );
        assert_eq!(
            chrome.site_sign_in.and_then(|s| s.words),
            sent_sign_in.and_then(|a| sent(a, "words"))
        );

        // The taf's own way, with the other way's button.
        let b = read(&answer).expect("its browsing reads");
        assert_eq!(
            (b.way.as_str(), b.title.as_str()),
            ("cloud", "Cloud browser")
        );
        assert_eq!(b.sites, ["portal.example", "shop.example"]);
        assert_eq!(b.refused, None);
        let switch = b.switch.expect("no refusal, so the switch");
        assert_eq!(switch.button, "Use your Chrome instead");
        assert_eq!(Some(switch.ask), sent(&answer["browsing"]["switch"], "ask"));
    }

    #[test]
    fn only_the_connection_nothing_uses_offers_disconnect() {
        let answer = contract("taf-setup-unused");
        let raw = answer["connections"].as_array().unwrap();
        let offers: Vec<(String, Unused)> = raw
            .iter()
            .filter_map(|c| Some((sent(c, "id")?, Connection::read(c).unused?)))
            .collect();
        let sent_offers = raw.iter().filter(|c| c["unused"].is_object()).count();
        assert_eq!(offers.len(), sent_offers);
        assert_eq!(offers.len(), 1);
        let (id, unused) = &offers[0];
        assert_eq!(id, "g_old");
        let u = &raw.iter().find(|c| c["id"] == "g_old").unwrap()["unused"];
        assert_eq!(
            unused,
            &Unused {
                words: sent(u, "words").unwrap(),
                remove: sent(u, "remove").unwrap(),
                confirm_title: sent(&u["confirm"], "title").unwrap(),
                confirm_body: sent(&u["confirm"], "body"),
            }
        );
        assert_eq!(unused.remove, "Disconnect");
        assert_eq!(unused.confirm_title, "Disconnect GitHub?");
        assert_eq!(unused.words, "No version of Rae uses this connection.");
        // These are app connections: no way, no sites, no Sign in again.
        for c in raw {
            let read = Connection::read(c);
            assert_eq!(
                (read.way_words, read.sites.len(), read.site_sign_in),
                (None, 0, None)
            );
        }
    }
}
