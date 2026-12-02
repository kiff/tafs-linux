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

fn texts(v: Option<&Value>, key: &str) -> Vec<String> {
    v.and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter_map(shown)
                .collect()
        })
        .unwrap_or_default()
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
        assert_eq!(ways[0].facts, ["One"]);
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
}
