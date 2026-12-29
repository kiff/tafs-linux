//! Account › Chrome (`ChromeViews.swift`, kiff/tafs `docs/chrome.md`): the Chromes paired to the account, and Unpair.
//! It shows only once planque offers Chromes and this person may connect tools: planque answers 404 while it doesn't,
//! and 403 for someone who may only view; either way the row isn't drawn, as the iPad's while `chromes` is nil.
//!
//! This computer lists them and unpairs one with its device key (planque's safe routes, `planque::Safe`). Pairing a
//! Chrome binds a phone's approval key the extension then trusts, so it stays on the phone: here, Pair a Chrome says so,
//! with "Approve on your phone instead".

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::words::{WordBook, WordsError};

/// One Chrome paired to the account (`PlanqueClient.Chrome`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chrome {
    pub id: String,
    pub name: String,
    pub browser: Option<String>,
    pub os: Option<String>,
    pub paired_at: Option<DateTime<Utc>>,
    /// The sites of its live connections, each once, in planque's order ("Your Chrome" 3 and 4):
    /// planque decides which are live (asked for or approved, not ended or failed), never this app.
    /// None from a planque that doesn't list them.
    pub sites: Vec<String>,
    /// The tafs whose connections it runs, by planque's name, each with its connection: what Remove access ends.
    pub tafs: Vec<ChromeTaf>,
    /// Every connection it runs lists its sites. One that lists none may be limited by its Card alone, and opens more than any list.
    pub keeps_to_sites: bool,
    /// Whether the person who paired it chose to keep pictures of its steps (`keep_pictures`).
    pub keep_pictures: bool,
    /// Whether the signed-in person paired it (`yours`): planque works it out as the pairer's subject
    /// equal to the signer's, never a name compared here. Only then is its pictures switch drawn.
    pub yours: bool,
}

/// A taf that a paired Chrome runs, and the connection it does it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromeTaf {
    pub grant: String,
    pub name: String,
}

/// A connection a Chrome runs, as planque lists it (`connections`).
#[derive(Deserialize)]
struct Connection {
    #[serde(default)]
    grant: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    sites: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Read {
    chrome_id: String,
    name: String,
    #[serde(default)]
    browser: Option<String>,
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    paired_at: Option<String>,
    #[serde(default)]
    connections: Option<Vec<Connection>>,
    #[serde(default)]
    keep_pictures: bool,
    #[serde(default)]
    yours: bool,
}

/// What planque's list answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// The Chromes, maybe none, and whether an Admin turned kept pictures off for every Chrome on the
    /// account (`pictures_off`).
    Chromes(Vec<Chrome>, bool),
    /// planque doesn't offer Chromes (404), or this person may only view (403): Account › Chrome isn't drawn.
    Hidden,
}

/// planque's answer to `GET …/chromes`, by its status: 2xx the list (none when it can't be read, as the iPad's decoder
/// fails it), 404 or 403 hidden; anything else is `None`, a read that failed.
pub fn listed(status: u16, body: &[u8]) -> Option<Listed> {
    match status {
        200..=299 => {
            #[derive(Deserialize)]
            struct List {
                chromes: Vec<Read>,
                #[serde(default)]
                pictures_off: bool,
            }
            let list: List = serde_json::from_slice(body).ok()?;
            Some(Listed::Chromes(
                list.chromes
                    .into_iter()
                    .map(|r| Chrome {
                        keeps_to_sites: r.connections.as_deref().is_some_and(|all| {
                            !all.is_empty()
                                && all
                                    .iter()
                                    .all(|c| c.sites.iter().flatten().any(|s| !s.trim().is_empty()))
                        }),
                        tafs: r
                            .connections
                            .iter()
                            .flatten()
                            .filter_map(|c| {
                                let said = |s: &Option<String>| {
                                    s.as_deref()
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_string)
                                };
                                Some(ChromeTaf {
                                    grant: said(&c.grant)?,
                                    name: said(&c.name)?,
                                })
                            })
                            .collect(),
                        id: r.chrome_id,
                        name: r.name,
                        browser: r.browser.filter(|b| !b.is_empty()),
                        os: r.os.filter(|o| !o.is_empty()),
                        paired_at: r
                            .paired_at
                            .and_then(|t| DateTime::parse_from_rfc3339(&t).ok())
                            .map(|t| t.with_timezone(&Utc)),
                        sites: {
                            let mut seen: Vec<String> = Vec::new();
                            for s in r
                                .connections
                                .into_iter()
                                .flatten()
                                .flat_map(|c| c.sites.unwrap_or_default())
                            {
                                if !s.trim().is_empty() && !seen.contains(&s) {
                                    seen.push(s);
                                }
                            }
                            seen
                        },
                        keep_pictures: r.keep_pictures,
                        yours: r.yours,
                    })
                    .collect(),
                list.pictures_off,
            ))
        }
        403 | 404 => Some(Listed::Hidden),
        _ => None,
    }
}

/// A Chrome's line under its name: "Chrome 157 on Windows", when planque knows both.
pub fn browser_on(w: &WordBook, c: &Chrome) -> Result<Option<String>, WordsError> {
    match (&c.browser, &c.os) {
        (Some(b), Some(o)) => Ok(Some(
            w.get("chrome.browser_on", &[("browser", b), ("system", o)])?,
        )),
        _ => Ok(None),
    }
}

/// The screen's lines (`ChromesView`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    pub title: String,
    pub none: String,
    pub footer: String,
    pub pair: String,
    pub profile_note: String,
    pub remove: String,
    /// Where to pair a Chrome (`chrome.pair_on_phone`): tafs on the phone. None in a language without those words; the screen
    /// then says this computer can't approve, as before.
    pub pair_on_phone: Option<String>,
}

pub fn lines(w: &WordBook) -> Result<Lines, WordsError> {
    Ok(Lines {
        title: w.line("chrome.title")?,
        none: w.line("chrome.none")?,
        footer: w.line("chrome.footer")?,
        pair: w.line("chrome.pair")?,
        profile_note: w.line("chrome.profile_note")?,
        remove: w.line("chrome.remove")?,
        pair_on_phone: w
            .raw("chrome.pair_on_phone")
            .is_some()
            .then(|| w.line("chrome.pair_on_phone"))
            .transpose()?,
    })
}

/// Unpair's question: "Unpair {name}".
pub fn remove_question(w: &WordBook, c: &Chrome) -> Result<String, WordsError> {
    w.get("chrome.remove_named", &[("name", &c.name)])
}

/// What it's used for, under its name ("Your Chrome" 4): "Used for wikipedia.org, shop.example";
/// none when it runs no connection.
pub fn used_for(w: &WordBook, c: &Chrome) -> Result<Option<String>, WordsError> {
    if c.sites.is_empty() {
        return Ok(None);
    }
    w.get("chrome.used_for", &[("sites", &c.sites.join(", "))])
        .map(Some)
}

/// What Unpair ends, in its question ("Your Chrome" 3): the connections that use it, which come
/// back only by connecting them again; none when it runs no connection.
pub fn unpair_ends(w: &WordBook, c: &Chrome) -> Result<Option<String>, WordsError> {
    if c.sites.is_empty() {
        return Ok(None);
    }
    w.get("chrome.unpair_ends", &[("sites", &c.sites.join(", "))])
        .map(Some)
}

/// Why the list couldn't be read.
pub fn not_loaded(w: &WordBook, why: &str) -> Result<String, WordsError> {
    w.get("chrome.not_loaded", &[("why", why)])
}

/// The "Pictures of pages" section's words (its six keys). None in a pin or a language
/// without them: the section isn't drawn, as Pair a Chrome's phone line isn't.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureLines {
    pub this_chrome: String,
    pub this_chrome_note: String,
    pub off_all: String,
    pub off_all_note: String,
    pub deleting: String,
    /// Under a switch greyed out because an Admin turned pictures off for every Chrome.
    pub admin_off: String,
    /// Under the pairer's switch while it's off: on again is the phone's. None until the words ship,
    /// which waits for a phone that draws the switch's on direction.
    pub on_from_phone: Option<String>,
}

pub fn picture_lines(w: &WordBook) -> Result<Option<PictureLines>, WordsError> {
    const KEYS: [&str; 6] = [
        "chrome.pictures_this_chrome",
        "chrome.pictures_this_chrome_note",
        "chrome.pictures_off_all",
        "chrome.pictures_off_all_note",
        "chrome.pictures_deleting",
        "chrome.pictures_admin_off",
    ];
    if KEYS.iter().any(|k| w.raw(k).is_none()) {
        return Ok(None);
    }
    Ok(Some(PictureLines {
        this_chrome: w.line(KEYS[0])?,
        this_chrome_note: w.line(KEYS[1])?,
        off_all: w.line(KEYS[2])?,
        off_all_note: w.line(KEYS[3])?,
        deleting: w.line(KEYS[4])?,
        admin_off: w.line(KEYS[5])?,
        on_from_phone: w
            .raw("chrome.pictures_on_from_phone")
            .is_some()
            .then(|| w.line("chrome.pictures_on_from_phone"))
            .transpose()?,
    }))
}

/// KIFF's capability for an Admin (`account.settings`, d-2026-12-14-pm-chrome-admin): only they turn
/// pictures off for every Chrome.
pub const ADMIN: &str = "account.settings";

/// One Chrome's pictures switch, drawn only on a Chrome the signed-in person paired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    /// Shown on: the pairer keeps pictures and no Admin turned them off.
    pub on: bool,
    /// This computer may turn it off. Turning on is signed from the phone, never here.
    pub may_turn_off: bool,
}

/// Why a switch is greyed out, when it is: an Admin's off for every Chrome, or, on this computer,
/// that on again is the phone's (when those words ship).
pub fn greyed_reason<'a>(sw: &Switch, pictures_off: bool, l: &'a PictureLines) -> Option<&'a str> {
    match (sw.may_turn_off, pictures_off) {
        (true, _) => None,
        (false, true) => Some(&l.admin_off),
        (false, false) => l.on_from_phone.as_deref(),
    }
}

/// What the section draws for one Chrome: its switch, only when `yours`.
pub fn switch(c: &Chrome, pictures_off: bool) -> Option<Switch> {
    c.yours.then(|| {
        let on = c.keep_pictures && !pictures_off;
        Switch {
            on,
            may_turn_off: on,
        }
    })
}

/// Whether the Admin's "Turn off for every Chrome" is drawn: for `account.settings` alone, while
/// pictures aren't already off. Back on is the phone's.
pub fn offers_off_all(capabilities: Option<&[String]>, pictures_off: bool) -> bool {
    !pictures_off && capabilities.is_some_and(|c| c.iter().any(|c| c == ADMIN))
}

/// Whether a section is drawn at all: a paired Chrome, and the words for it.
pub fn draws_section(chromes: &[Chrome], lines: Option<&PictureLines>) -> bool {
    !chromes.is_empty() && lines.is_some()
}

/// planque's answer to an off: whether some kept pictures are left for its hourly sweep
/// (`"deleting": true`); then the section says they're being deleted, never that they're gone.
pub fn deleting(body: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("deleting").and_then(|d| d.as_bool()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_chrome_says_what_it_is_used_for_and_what_unpair_ends() {
        let Some(Listed::Chromes(c, _)) = listed(
            200,
            br#"{"chromes":[{"chrome_id":"chr_1","name":"Work","connections":[{"grant":"g1","name":"Rae","sites":["wikipedia.org","shop.example"]},{"grant":"g2","name":"Bo","sites":["wikipedia.org"]},{"grant":"g3","name":"Al","sites":null}]},{"chrome_id":"chr_2","name":"Home","connections":[]},{"chrome_id":"chr_3","name":"Old"}]}"#,
        ) else {
            panic!("a list");
        };
        // Each site once, in planque's order.
        assert_eq!(c[0].sites, ["wikipedia.org", "shop.example"]);
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert_eq!(
            used_for(&w, &c[0]).unwrap().as_deref(),
            Some("Used for wikipedia.org, shop.example")
        );
        assert_eq!(
            unpair_ends(&w, &c[0]).unwrap().as_deref(),
            Some("Unpairing ends the connections that use it: wikipedia.org, shop.example. They come back only when you connect them again.")
        );
        // None live, or a planque that doesn't list them: nothing said.
        for chrome in &c[1..] {
            assert!(chrome.sites.is_empty());
            assert_eq!(used_for(&w, chrome).unwrap(), None);
            assert_eq!(unpair_ends(&w, chrome).unwrap(), None);
        }
    }

    #[test]
    fn the_list_reads_and_a_403_or_404_hides_it() {
        let Some(Listed::Chromes(c, _)) = listed(
            200,
            br#"{"chromes":[{"chrome_id":"chr_1","name":"Work laptop","browser":"Chrome 157","os":"Windows","paired_at":"2026-11-22T16:30:00Z"},{"chrome_id":"chr_2","name":"Home","browser":"","os":"macOS"}]}"#,
        ) else {
            panic!("a list");
        };
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].id, "chr_1");
        assert!(c[0].paired_at.is_some());
        assert_eq!(c[1].browser, None);
        assert_eq!(listed(404, b""), Some(Listed::Hidden));
        assert_eq!(listed(403, b"{}"), Some(Listed::Hidden));
        assert_eq!(listed(500, b""), None);
        assert_eq!(listed(200, b"{}"), None);
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert_eq!(
            browser_on(&w, &c[0]).unwrap().as_deref(),
            Some("Chrome 157 on Windows")
        );
        assert_eq!(browser_on(&w, &c[1]).unwrap(), None);
        assert_eq!(remove_question(&w, &c[0]).unwrap(), "Unpair Work laptop");
    }

    fn mine(yours: bool, keep: bool) -> Chrome {
        Chrome {
            tafs: vec![],
            keeps_to_sites: false,
            id: "chr_1".into(),
            name: "Work".into(),
            browser: None,
            os: None,
            paired_at: None,
            sites: vec![],
            keep_pictures: keep,
            yours,
        }
    }

    /// The switch is the pairer's alone, from planque's `yours`: two Chromes paired by different
    /// people, and only the signed-in person's draws one. Planted: reading `yours` as always true.
    #[test]
    fn only_the_pairers_chrome_draws_its_pictures_switch() {
        let Some(Listed::Chromes(c, off)) = listed(
            200,
            br#"{"chromes":[{"chrome_id":"chr_1","name":"Mine","keep_pictures":true,"yours":true},{"chrome_id":"chr_2","name":"Theirs","keep_pictures":true,"yours":false},{"chrome_id":"chr_3","name":"Old"}],"pictures_off":false}"#,
        ) else {
            panic!("a list");
        };
        assert!(!off);
        assert_eq!(
            switch(&c[0], off),
            Some(Switch {
                on: true,
                may_turn_off: true
            })
        );
        assert_eq!(switch(&c[1], off), None, "another person's Chrome");
        assert_eq!(switch(&c[2], off), None, "a planque that doesn't say yours");
    }

    /// Once off, by the pairer or an Admin, the switch shows off and can't be turned on here.
    #[test]
    fn an_off_switch_is_never_turned_on_from_this_computer() {
        assert_eq!(
            switch(&mine(true, false), false),
            Some(Switch {
                on: false,
                may_turn_off: false
            })
        );
        assert_eq!(
            switch(&mine(true, true), true),
            Some(Switch {
                on: false,
                may_turn_off: false
            })
        );
        let Some(Listed::Chromes(_, off)) = listed(200, br#"{"chromes":[],"pictures_off":true}"#)
        else {
            panic!("a list");
        };
        assert!(off);
    }

    /// "Turn off for every Chrome" is an Admin's (`account.settings`), and only while pictures
    /// aren't off already. Planted: dropping the capability check.
    #[test]
    fn only_an_admin_turns_pictures_off_for_every_chrome() {
        let admin = vec!["cards.manage".to_string(), ADMIN.to_string()];
        let member = vec!["holds.answer".to_string(), "account.export".to_string()];
        assert!(offers_off_all(Some(&admin), false));
        assert!(!offers_off_all(Some(&admin), true), "already off");
        assert!(!offers_off_all(Some(&member), false));
        assert!(!offers_off_all(None, false));
    }

    #[test]
    fn a_deleting_answer_says_deleting_and_nothing_else_does() {
        assert!(deleting(br#"{"pictures_off":true,"deleting":true}"#));
        assert!(!deleting(br#"{"pictures_off":true,"deleting":false}"#));
        assert!(!deleting(br#"{"chrome_id":"chr_1","keep_pictures":false}"#));
        assert!(!deleting(b"not json"));
    }

    /// The section needs a paired Chrome and its six words; a pin without them draws no
    /// section, and the same words with the five added draw it in full.
    #[test]
    fn the_section_is_drawn_only_with_its_words_and_a_chrome() {
        let root = std::env::temp_dir().join(format!("tafs-pictures-words-{}", std::process::id()));
        let dir = root.join("en");
        std::fs::create_dir_all(&dir).unwrap();
        let six = [
            ("chrome.pictures_this_chrome", "Pictures from this Chrome"),
            (
                "chrome.pictures_this_chrome_note",
                "Turning this off also deletes the pictures this Chrome kept.",
            ),
            ("chrome.pictures_off_all", "Turn off for every Chrome"),
            (
                "chrome.pictures_off_all_note",
                "Pictures of pages stop for every Chrome on this account, and the pictures kept are deleted.",
            ),
            ("chrome.pictures_deleting", "Deleting the pictures kept…"),
            (
                "chrome.pictures_admin_off",
                "An admin turned off pictures of pages for every Chrome on this account.",
            ),
        ];
        for f in std::fs::read_dir(WordBook::default_root().join("en")).unwrap() {
            let f = f.unwrap().path();
            let mut v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            if f.file_name().is_some_and(|n| n == "chrome.json") {
                if let Some(o) = v.as_object_mut() {
                    for (k, t) in six {
                        o.insert(k.into(), t.into());
                    }
                }
            }
            std::fs::write(dir.join(f.file_name().unwrap()), v.to_string()).unwrap();
        }
        let with = WordBook::load(&root, "en").unwrap();
        let l = picture_lines(&with).unwrap().expect("the six words");
        assert_eq!(l.off_all, "Turn off for every Chrome");
        // Greyed by an Admin: says so. Off by its pairer, with no phone line yet: no reason drawn.
        let greyed = Switch {
            on: false,
            may_turn_off: false,
        };
        assert_eq!(greyed_reason(&greyed, true, &l), Some(l.admin_off.as_str()));
        assert_eq!(greyed_reason(&greyed, false, &l), None);
        let phone = PictureLines {
            on_from_phone: Some("Turn this on again from your phone.".into()),
            ..l.clone()
        };
        assert_eq!(
            greyed_reason(&greyed, false, &phone),
            Some("Turn this on again from your phone.")
        );
        let on = Switch {
            on: true,
            may_turn_off: true,
        };
        assert_eq!(greyed_reason(&on, false, &phone), None);
        assert!(draws_section(&[mine(true, true)], Some(&l)));
        assert!(!draws_section(&[], Some(&l)), "no Chrome paired");
        let _ = std::fs::remove_dir_all(&root);

        // A pin whose words lack any of the five: no section.
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        if en.raw("chrome.pictures_off_all").is_none() {
            assert_eq!(picture_lines(&en).unwrap(), None);
            assert!(!draws_section(&[mine(true, true)], None));
        }
    }

    #[test]
    fn every_shipped_language_has_the_screen() {
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            lines(&w).unwrap_or_else(|e| panic!("{lang}: {e:?}"));
            assert!(!not_loaded(&w, "x").unwrap().contains('{'), "{lang}");
        }
    }

    /// Pair a Chrome is the phone's (the extension trusts only the phone's approval key), so this
    /// computer says where to go; a language without those words says it can't approve, never nothing.
    #[test]
    fn pair_a_chrome_says_to_pair_it_from_the_phone() {
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let said = lines(&en)
            .unwrap()
            .pair_on_phone
            .expect("the shared words say where to pair a Chrome");
        assert_eq!(said, en.line("chrome.pair_on_phone").unwrap());
        assert!(said.contains("Pair a Chrome"), "{said}");

        // The same words with that line taken out: no line, so the screen says this computer can't approve.
        let root = std::env::temp_dir().join(format!("tafs-pair-on-phone-{}", std::process::id()));
        let dir = root.join("en");
        std::fs::create_dir_all(&dir).unwrap();
        for f in std::fs::read_dir(WordBook::default_root().join("en")).unwrap() {
            let f = f.unwrap().path();
            let mut v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            if let Some(o) = v.as_object_mut() {
                o.remove("chrome.pair_on_phone");
            }
            std::fs::write(dir.join(f.file_name().unwrap()), v.to_string()).unwrap();
        }
        let without = WordBook::load(&root, "en").unwrap();
        assert_eq!(lines(&without).unwrap().pair_on_phone, None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Attack: a taf that a Chrome runs is named with no way to end it, or a connection with no name stands as an empty row.
    #[test]
    fn a_chrome_names_its_tafs_with_the_connection_of_each() {
        let body = br#"{"chromes":[{"chrome_id":"c1","name":"Work laptop","connections":[
            {"grant":"g1","name":"Rae","sites":["a.example"]},{"grant":"g2","name":" ","sites":[]},{"name":"Bo"}]},
            {"chrome_id":"c2","name":"Studio"}]}"#;
        let Some(Listed::Chromes(all, _)) = listed(200, body) else {
            panic!("not read")
        };
        let tafs: Vec<_> = all[0]
            .tafs
            .iter()
            .map(|t| (t.grant.as_str(), t.name.as_str()))
            .collect();
        assert_eq!(tafs, [("g1", "Rae")]);
        assert!(all[1].tafs.is_empty());
    }

    /// Attack: "Each taf opens only the sites its connection lists" is said of a Chrome where one of them lists none.
    #[test]
    fn it_keeps_to_sites_only_where_every_connection_lists_them() {
        let keeps = |connections: &str| {
            let body = format!(
                r#"{{"chromes":[{{"chrome_id":"c","name":"n","connections":{connections}}}]}}"#
            );
            let Some(Listed::Chromes(all, _)) = listed(200, body.as_bytes()) else {
                panic!("not read")
            };
            all[0].keeps_to_sites
        };
        let one = r#"{"grant":"g1","name":"Rae","sites":["a.example"]}"#;
        assert!(keeps(&format!("[{one}]")));
        for other in [
            r#"{"grant":"g2","name":"Bo"}"#,
            r#"{"grant":"g2","name":"Bo","sites":[]}"#,
            r#"{"grant":"g2","sites":[" "]}"#,
        ] {
            assert!(!keeps(&format!("[{one},{other}]")), "{other}");
        }
        assert!(!keeps("[]"));
    }
}
