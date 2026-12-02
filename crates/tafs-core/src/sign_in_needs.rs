//! A saved sign-in a taf needs its owner for, as Home lists it for Needs you (`sign_ins`; kiff/tafs
//! `docs/api.md`, "Needs you, and the run that waits"), the iPad's `SignInNeed`: soon
//! (`sign_in_soon`, with Later), or stopped, holding a run before it starts (`sign_in_stopped`, with
//! Skip this run). Later and Skip this run are tafs cloud's "not now", sent as the session with
//! `{}`: nothing is signed.

use serde_json::Value;

use crate::access::escaped;
use crate::browser_ways::shown;

/// A sign-in item's words, every one tafs cloud's: the line above the title (none from a tafs
/// cloud before it), the title and line, Sign in again's words, the other button's (Later, or Skip
/// this run), and Why? with its label, the label only with a why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInNeedWords {
    pub eyebrow: Option<String>,
    pub title: String,
    pub line: String,
    pub sign_in: String,
    pub other: String,
    pub why: Option<String>,
    pub why_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInNeed {
    pub kind: String,
    pub grant: String,
    pub site: String,
    pub taf_id: String,
    pub taf_name: String,
    pub words: SignInNeedWords,
}

impl SignInNeed {
    /// Per taf: two tafs held on one site are two items, each with its own run and its own Skip.
    pub fn id(&self) -> String {
        format!("{}|{}|{}|{}", self.kind, self.grant, self.site, self.taf_id)
    }

    pub fn stopped(&self) -> bool {
        self.kind == "sign_in_stopped"
    }

    /// The other button's call: Skip this run for a stopped sign-in, Later for one soon.
    pub fn put_off_path(&self) -> String {
        if self.stopped() {
            skip_path(&self.taf_id)
        } else {
            later_path(&self.grant, &self.site)
        }
    }
}

/// Home's `sign_ins`, each read on its own: one of a kind this app doesn't draw, without its
/// connection, site or taf, or without every word it needs (its title, line, Sign in again, and
/// Later or Skip this run) is left out, never the rest. A list that doesn't read is none. Its
/// times are never read: tafs cloud's line says them.
pub fn read(home: &Value) -> Vec<SignInNeed> {
    home.get("sign_ins").map(read_list).unwrap_or_default()
}

/// `sign_ins` itself: none when it isn't a list.
pub fn read_list(items: &Value) -> Vec<SignInNeed> {
    items
        .as_array()
        .map(|items| items.iter().filter_map(item).collect())
        .unwrap_or_default()
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().and_then(shown)
}

/// Swift's `.whitespaces`: spaces and tabs, never line breaks.
fn trim_spaces(s: &str) -> &str {
    let space = |c: char| {
        c == '\t'
            || (c.is_whitespace()
                && !matches!(
                    c,
                    '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
                ))
    };
    s.trim_matches(space)
}

fn item(i: &Value) -> Option<SignInNeed> {
    let kind = i.get("kind")?.as_str()?;
    if kind != "sign_in_soon" && kind != "sign_in_stopped" {
        return None;
    }
    let (grant, site) = (text(i, "grant")?, text(i, "site")?);
    // The taf is read whole, as the iPad's {id, name}: both text, and an id that isn't only
    // spaces. Without it there's no run to skip and no one to name.
    let taf = i.get("taf").filter(|t| t.is_object())?;
    let (id, name) = (taf.get("id")?.as_str()?, taf.get("name")?.as_str()?);
    if trim_spaces(id).is_empty() {
        return None;
    }
    let w = i.get("words").filter(|w| w.is_object())?;
    let stopped = kind == "sign_in_stopped";
    let why = text(w, "why");
    Some(SignInNeed {
        kind: kind.to_string(),
        grant,
        site,
        taf_id: id.to_string(),
        taf_name: name.to_string(),
        words: SignInNeedWords {
            eyebrow: text(w, "eyebrow"),
            title: text(w, "title")?,
            line: text(w, "line")?,
            sign_in: text(w, "sign_in")?,
            other: text(w, if stopped { "skip" } else { "later" })?,
            why_title: why.as_ref().and_then(|_| text(w, "why_title")),
            why,
        },
    })
}

/// Later on a sign-in that needs the owner soon: hidden until planque's next check of that site.
pub fn later_path(grant: &str, site: &str) -> String {
    format!(
        "/v1/needs-you/sign-in/{}/{}/later",
        escaped(grant),
        escaped(site)
    )
}

/// Skip this run, on the run a stopped sign-in holds: that run's item goes.
pub fn skip_path(taf: &str) -> String {
    format!("/v1/tafs/{}/held-sign-in/skip", escaped(taf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(other: &str) -> Value {
        json!({"title": "Sign in to supplier-portal.example", "line": "Month end needs it by Tue 2 Dec.",
               "sign_in": "Sign in again", other: "Later", "why": "The site set it to end.", "why_title": "Why?"})
    }

    #[test]
    fn each_item_is_read_on_its_own() {
        let home = json!({"sign_ins": [
            {"kind": "sign_in_soon", "grant": "grt_1", "site": "supplier-portal.example",
             "taf": {"id": "taf_1", "name": "Month end"}, "words": words("later")},
            {"kind": "sign_in_stopped", "grant": "grt_1", "site": "supplier-portal.example",
             "taf": {"id": "taf_2", "name": "Payroll"}, "words": words("skip")},
            {"kind": "sign_in_other", "grant": "grt_1", "site": "s", "taf": {"id": "t", "name": "n"}, "words": words("later")},
            {"kind": "sign_in_soon", "site": "s", "taf": {"id": "t", "name": "n"}, "words": words("later")},
            {"kind": "sign_in_soon", "grant": "g", "site": "s", "taf": {"id": " \t", "name": "n"}, "words": words("later")},
            {"kind": "sign_in_soon", "grant": "g", "site": "s", "taf": {"id": "t", "name": 7}, "words": words("later")},
            {"kind": "sign_in_soon", "grant": "g", "site": "s", "taf": "t", "words": words("later")},
            {"kind": "sign_in_soon", "grant": "g", "site": "s", "taf": {"id": "t", "name": "n"}, "words": "w"},
            {"kind": "sign_in_stopped", "grant": "g", "site": "s", "taf": {"id": "t", "name": "n"}, "words": words("later")}
        ]});
        let needs = read(&home);
        assert_eq!(needs.len(), 2);
        assert_eq!(
            needs[0].id(),
            "sign_in_soon|grt_1|supplier-portal.example|taf_1"
        );
        assert!(!needs[0].stopped());
        assert_eq!(needs[0].words.other, "Later");
        assert_eq!(needs[0].words.why_title.as_deref(), Some("Why?"));
        assert!(needs[1].stopped());
        assert_eq!(needs[1].taf_name, "Payroll");
        assert!(read(&json!({"sign_ins": 3})).is_empty());
        assert!(read(&json!({})).is_empty());
    }

    #[test]
    fn why_title_comes_only_with_a_why_and_marks_are_dropped() {
        let home = json!({"sign_ins": [{"kind": "sign_in_soon", "grant": "g", "site": "s",
            "taf": {"id": "t", "name": "n"},
            "words": {"title": "\u{202E}T", "line": "L", "sign_in": "S", "later": "Later", "why_title": "Why?"}}]});
        let need = &read(&home)[0];
        assert_eq!(need.words.title, "T");
        assert_eq!(need.words.why, None);
        assert_eq!(need.words.why_title, None);
    }

    #[test]
    fn the_paths_escape_their_parts() {
        assert_eq!(
            later_path("g/1", "shop.example"),
            "/v1/needs-you/sign-in/g%2F1/shop.example/later"
        );
        assert_eq!(skip_path("taf 1"), "/v1/tafs/taf%201/held-sign-in/skip");
    }
}
