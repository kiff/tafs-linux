//! A taf's fill and click that KIFF refused because it's closed on its Card, as Home lists it for
//! Needs you (`refusals`; kiff/tafs `docs/api.md`, "Needs you, refusals"), the phones'
//! `RefusalItem`: its words, and the message its button writes in Coach about the taf for the
//! owner to send. Coach drafts the Card's change; the owner signs it. Nothing is sent from the
//! card.

use std::collections::HashSet;

use serde_json::Value;

use crate::browser_ways::shown;

/// A refusal card's words, every one tafs cloud's: its title, its line, and the button's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusalWords {
    pub title: String,
    pub body: String,
    pub add: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub id: String,
    /// The taf Coach is asked about (`ask.taf`), tafs cloud's id.
    pub ask_taf: String,
    /// What the button writes in Coach's box (`ask.message`).
    pub ask_message: String,
    /// The taf's name, only when `taf.id` is the taf asked about: it names Coach's conversation.
    pub taf_name: Option<String>,
    pub words: RefusalWords,
}

/// Home's `refusals`, as the phones' `EachRefusal`: one of a kind or action this app doesn't
/// know, or without the ask and every word its button needs, is left out, never the rest; so is a
/// repeat of an id already read. A list that doesn't read is none.
pub fn read_list(items: &Value) -> Vec<Refusal> {
    let mut seen = HashSet::new();
    items
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(item)
                .filter(|r| seen.insert(r.id.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_str().and_then(shown)
}

fn item(i: &Value) -> Option<Refusal> {
    if i.get("kind")?.as_str()? != "refusal" || i.get("action")?.as_str()? != "open_card" {
        return None;
    }
    let id = i.get("id")?.as_str().filter(|s| !s.trim().is_empty())?;
    let ask = i.get("ask").filter(|a| a.is_object())?;
    let ask_taf = ask.get("taf")?.as_str().filter(|s| !s.trim().is_empty())?;
    let w = i.get("words").filter(|w| w.is_object())?;
    let taf_name = i
        .get("taf")
        .filter(|t| t.get("id").and_then(Value::as_str) == Some(ask_taf))
        .and_then(|t| text(t, "name"));
    Some(Refusal {
        id: id.to_string(),
        ask_taf: ask_taf.to_string(),
        ask_message: text(ask, "message")?,
        taf_name,
        words: RefusalWords {
            title: text(w, "title")?,
            body: text(w, "body")?,
            add: text(w, "add")?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// tafs cloud's `contracts/home-refusals.json`, copied byte for byte from tafs main at
    /// 05d2a46 into tests/fixtures/refusals/, because this app's pin doesn't hold it yet: once the
    /// pin moves past it, this reads shared/contracts/ instead.
    fn contract() -> Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/refusals/home-refusals.json"
        );
        let v: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        v["answer"].clone()
    }

    fn sent() -> Value {
        contract()["refusals"][0].clone()
    }

    /// The contract's refusal with one field changed, or taken out with `None`.
    fn changed(path: &str, value: Option<Value>) -> Value {
        let mut item = sent();
        let parts: Vec<&str> = path.split('.').collect();
        let mut at = &mut item;
        for p in &parts[..parts.len() - 1] {
            at = at.get_mut(*p).unwrap();
        }
        let o = at.as_object_mut().unwrap();
        match value {
            Some(v) => o.insert(parts[parts.len() - 1].to_string(), v),
            None => o.remove(parts[parts.len() - 1]),
        };
        item
    }

    #[test]
    fn home_reads_the_contracts_refusal_with_every_word_tafs_clouds() {
        let items = read_list(&contract()["refusals"]);
        let s = sent();
        assert_eq!(items.len(), 1);
        let r = &items[0];
        assert_eq!(r.id, s["id"].as_str().unwrap());
        assert_eq!(r.ask_taf, s["ask"]["taf"].as_str().unwrap());
        assert_eq!(r.ask_message, s["ask"]["message"].as_str().unwrap());
        assert_eq!(r.taf_name.as_deref(), s["taf"]["name"].as_str());
        assert_eq!(
            r.words,
            RefusalWords {
                title: s["words"]["title"].as_str().unwrap().into(),
                body: s["words"]["body"].as_str().unwrap().into(),
                add: s["words"]["add"].as_str().unwrap().into(),
            }
        );
        assert_eq!(r.words.add, "Add it to its Card");
    }

    #[test]
    fn one_this_app_cant_draw_or_act_on_is_left_out_never_the_rest() {
        let cases: [(&str, Option<Value>); 11] = [
            ("kind", Some(json!("refusal_v2"))),
            ("kind", None),
            ("action", Some(json!("open_settings"))),
            ("action", None),
            ("id", Some(json!("  "))),
            ("ask.taf", Some(json!(""))),
            ("ask.message", Some(json!(" "))),
            ("ask", Some(json!("taf"))),
            ("words.title", None),
            ("words.body", Some(json!(""))),
            ("words.add", Some(json!("\u{202E}"))),
        ];
        for (path, value) in cases {
            let other = changed("id", Some(json!("refusal:run3:browse_act")));
            let items = read_list(&json!([changed(path, value.clone()), other]));
            assert_eq!(items.len(), 1, "{path} = {value:?}");
            assert_eq!(items[0].id, "refusal:run3:browse_act", "{path}");
        }
    }

    #[test]
    fn a_repeat_of_an_id_is_read_once_the_first() {
        let again = changed("words.title", Some(json!("Another title")));
        let items = read_list(&json!([sent(), again]));
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].words.title,
            "It needs to fill in and click on decathlon.fr"
        );
    }

    #[test]
    fn a_list_that_doesnt_read_is_none_and_a_wrong_entry_is_skipped() {
        assert!(read_list(&json!({})).is_empty());
        assert!(read_list(&json!(3)).is_empty());
        assert_eq!(read_list(&json!([1, "x", null, sent()])).len(), 1);
    }

    #[test]
    fn the_tafs_name_names_coach_only_when_its_the_taf_asked_about() {
        let other = changed("taf.id", Some(json!("taf-bbbb0000000000000000")));
        assert_eq!(read_list(&json!([other]))[0].taf_name, None);
        assert_eq!(read_list(&json!([changed("taf", None)]))[0].taf_name, None);
    }

    #[test]
    fn direction_characters_are_taken_out_of_the_words() {
        let item = changed("words.title", Some(json!("\u{202E}decathlon.fr")));
        assert_eq!(read_list(&json!([item]))[0].words.title, "decathlon.fr");
    }
}
