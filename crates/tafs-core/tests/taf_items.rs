//! A taf's items on Linux, against tafs cloud's own contract (`contracts/taf-item.json`) and its
//! one fixture set (`contracts/items-fixtures.json`, written by tafs cloud from a fixed seed): every
//! served item reads and makes a generic card; the same item with its kind and look renamed makes
//! the same card; a newer tafs cloud's item falls back; and no source reads an item's kind or look
//! to choose a drawing.

use serde_json::{json, Value};
use tafs_core::taf_items::{self, Link, Preview, ICONS, KNOWN_ACTIONS, TONES};

fn shared(path: &str) -> Value {
    let full = format!("{}/../../shared/{path}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice(&std::fs::read(&full).unwrap_or_else(|e| panic!("{full}: {e}"))).unwrap()
}

/// Every item tafs cloud served in the fixtures, with its name and what it expects: the scenarios,
/// the generated and hostile calls that were kept, the newer tafs cloud's items, and the
/// right-to-left viewer's.
fn served() -> Vec<(String, Value, String)> {
    let f = shared("contracts/items-fixtures.json");
    let mut all = vec![];
    for group in ["scenarios", "generated", "hostile", "served_only"] {
        for x in f[group].as_array().into_iter().flatten() {
            if x["served"].is_object() {
                all.push((
                    format!("{group}: {}", x["name"]),
                    x["served"].clone(),
                    x["expect"].as_str().unwrap_or("served").to_string(),
                ));
            }
        }
    }
    for viewer in f["right_to_left"].as_array().into_iter().flatten() {
        for x in viewer["items"].as_array().into_iter().flatten() {
            if x["served"].is_object() {
                all.push((
                    format!("right_to_left: {}", x["name"]),
                    x["served"].clone(),
                    "served".into(),
                ));
            }
        }
    }
    all
}

fn item(served: &Value) -> taf_items::Item {
    taf_items::read(served).expect("didn't read")
}

fn displays(served: &Value) -> Vec<String> {
    served["facts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| f["display"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn every_served_fixture_reads_and_makes_a_card_with_an_icon_and_a_tone_the_contract_names() {
    let all = served();
    assert!(
        all.len() >= 15,
        "the fixture set: {} served items",
        all.len()
    );
    for (name, served, _) in all {
        let card = taf_items::card(&item(&served));
        assert!(
            ICONS.contains(&card.icon.as_str()),
            "{name}: icon {}",
            card.icon
        );
        assert!(
            TONES.contains(&card.tone.as_str()),
            "{name}: tone {}",
            card.tone
        );
        assert!(
            !card.title.text.is_empty() && !card.source.is_empty(),
            "{name}: a title and a source line"
        );
    }
}

#[test]
fn each_scenario_draws_every_part_it_serves() {
    let count = |v: &Value| v.as_array().map_or(0, Vec::len);
    for (name, served, _) in served()
        .into_iter()
        .filter(|s| s.0.starts_with("scenarios"))
    {
        let card = taf_items::card(&item(&served));
        assert_eq!(
            served["headline"].is_null(),
            card.headline.is_none(),
            "{name}"
        );
        assert_eq!(count(&served["facts"]), card.facts.len(), "{name}");
        assert_eq!(count(&served["steps"]), card.steps.len(), "{name}");
        assert_eq!(count(&served["links"]), card.links.len(), "{name}");
        assert_eq!(
            served["preview"].is_null(),
            card.preview.is_none(),
            "{name}: preview"
        );
        // Every display is the one tafs cloud served, character for character.
        let drawn: Vec<String> = card.facts.iter().map(|f| f.display.clone()).collect();
        assert_eq!(displays(&served), drawn, "{name}");
    }
}

#[test]
fn the_same_item_with_its_kind_and_look_renamed_makes_the_same_card() {
    for (i, (name, served, _)) in served().into_iter().enumerate() {
        let mut renamed = served.clone();
        renamed["kind"] = json!(format!("k{i}x7q2"));
        if !served["look"].is_null() {
            renamed["look"] = json!(format!("l{i}x7q2"));
        }
        assert_eq!(
            taf_items::card(&item(&renamed)),
            taf_items::card(&item(&served)),
            "{name}"
        );
        // A look set on every item, of any length, or taken off every one, changes nothing: a read
        // keyed on whether a look is there would show here, not only in the source scan.
        let card = taf_items::card(&item(&served));
        for look in [json!("x"), json!(format!("look-{i}-{}", "z".repeat(40)))] {
            let mut with = served.clone();
            with["look"] = look;
            assert_eq!(taf_items::card(&item(&with)), card, "{name}: with a look");
        }
        let mut without = served.clone();
        without.as_object_mut().unwrap().remove("look");
        assert_eq!(
            taf_items::card(&item(&without)),
            card,
            "{name}: with no look"
        );
    }
}

#[test]
fn a_newer_tafs_clouds_item_draws_as_the_generic_cards_fallback() {
    let newer: Vec<_> = served().into_iter().filter(|s| s.2 == "generic").collect();
    assert!(!newer.is_empty());
    for (name, served, _) in newer {
        let it = item(&served);
        let card = taf_items::card(&it);
        if !ICONS.contains(&it.icon.as_str()) {
            assert_eq!(card.icon, "item", "{name}");
        }
        if !TONES.contains(&it.state.tone.as_str()) {
            assert_eq!(card.tone, "neutral", "{name}");
        }
    }
}

#[test]
fn the_icons_and_tones_linux_knows_are_exactly_the_contracts_lists() {
    let c = shared("contracts/taf-item.json");
    let sorted = |v: &Value| {
        let mut l: Vec<String> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i.as_str().unwrap().to_string())
            .collect();
        l.sort();
        l
    };
    let mine = |l: &[&str]| {
        let mut l: Vec<String> = l.iter().map(|s| s.to_string()).collect();
        l.sort();
        l
    };
    assert_eq!(sorted(&c["icons"]), mine(&ICONS));
    assert_eq!(sorted(&c["tones"]), mine(&TONES));
}

#[test]
fn an_action_id_this_app_doesnt_know_draws_no_button() {
    for (name, served, _) in served() {
        assert!(
            taf_items::card(&item(&served))
                .actions
                .iter()
                .all(|a| KNOWN_ACTIONS.contains(&a.id.as_str())),
            "{name}"
        );
    }
    let mut with = served()[0].1.clone();
    with["actions"] = json!([{"id": "refund_everything", "label": "Refund everything"}]);
    assert_eq!(item(&with).actions.len(), 1);
    assert!(taf_items::card(&item(&with)).actions.is_empty());
}

#[test]
fn a_value_the_taf_quoted_stays_marked_as_quoted() {
    let quoted: Vec<_> = served()
        .iter()
        .flat_map(|s| item(&s.1).facts)
        .filter(|f| f.by.as_deref() == Some("them"))
        .collect();
    assert!(!quoted.is_empty());
    assert!(quoted.iter().all(|f| f.quoted()));
}

/// Someone else's words the taf quoted stay marked wherever the card draws them: the title, the
/// note, a step and a text preview, as served.
#[test]
fn words_the_taf_quoted_stay_marked_in_every_part_the_card_draws() {
    let by = |v: &Value| v["by"].as_str() == Some("them");
    let mut titles = 0;
    for (name, served, _) in served() {
        let card = taf_items::card(&item(&served));
        assert_eq!(card.title.quoted(), by(&served["title"]), "{name}: title");
        titles += usize::from(card.title.quoted());
        if let Some(note) = &card.note {
            assert_eq!(note.quoted(), by(&served["state"]["note"]), "{name}: note");
        }
        for (s, step) in served["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(&card.steps)
        {
            assert_eq!(step.by == "them", by(s), "{name}: step");
        }
        if let Some(Preview::Text(t)) = &card.preview {
            assert_eq!(t.quoted(), by(&served["preview"]), "{name}: preview");
        }
    }
    assert!(titles > 0, "a scenario whose title the taf quoted");
}

#[test]
fn a_right_to_left_viewers_displays_keep_their_marks_as_served() {
    let mut checked = 0;
    for viewer in shared("contracts/items-fixtures.json")["right_to_left"]
        .as_array()
        .unwrap()
    {
        for x in viewer["items"].as_array().unwrap() {
            let served = &x["served"];
            let it = item(served);
            let want = displays(served);
            let got: Vec<String> = it.facts.iter().map(|f| f.display.clone()).collect();
            assert_eq!(want, got);
            if let Some(h) = served["headline"]["display"].as_str() {
                assert_eq!(h, it.headline.unwrap().display);
            }
            checked += want.len();
        }
    }
    assert!(checked > 0, "the right-to-left fixtures' displays");
}

#[test]
fn a_preview_of_a_type_this_app_doesnt_know_is_drawn_as_nothing_and_the_item_still_reads() {
    let mut served = served()[0].1.clone();
    served["preview"] = json!({"type": "hologram", "src": "x"});
    let it = item(&served);
    assert_eq!(it.preview, Some(Preview::Unknown));
    assert_eq!(taf_items::card(&it).preview, None);
}

#[test]
fn a_link_opens_only_over_https_to_the_host_the_item_names() {
    let link = |url: &str| Link {
        text: "Open".into(),
        host: "admin.shopify.com".into(),
        url: url.into(),
    };
    assert!(taf_items::opens(&link(
        "https://admin.shopify.com/store/x/orders/1"
    )));
    // The host is compared as a host, whatever its case on either side.
    assert!(taf_items::opens(&Link {
        text: "Open".into(),
        host: "Booking.example.com".into(),
        url: "https://booking.example.com/x".into(),
    }));
    assert!(taf_items::opens(&link("https://ADMIN.Shopify.com/x")));
    for refused in [
        "http://admin.shopify.com/store",
        "https://evil.example/admin.shopify.com",
        "https://user@admin.shopify.com/",
        "https://admin.shopify.com:8443/",
        "not a url",
    ] {
        assert!(!taf_items::opens(&link(refused)), "{refused}");
    }
    for (name, served, _) in served() {
        for l in item(&served).links {
            assert!(taf_items::opens(&l), "{name}: {}", l.url);
        }
    }
    // What opens is the address as it was checked: a served string that another reader could
    // take for another host either doesn't open or opens as admin.shopify.com's own address.
    for odd in [
        "https://admin.shopify.com\\@evil.example/",
        "https://admin.shopify.com\\evil.example/",
        "https:admin.shopify.com/x",
        " https://admin.shopify.com/x",
        "https://admin.shopify.com\t/x",
    ] {
        if let Some(u) = taf_items::opened(&link(odd)) {
            let opened = u.as_str();
            assert!(
                opened.starts_with("https://admin.shopify.com/")
                    && !opened.contains(['\\', '\t', ' ']),
                "{odd:?} opens {opened:?}"
            );
            assert_eq!(
                url::Url::parse(opened).unwrap().host_str(),
                Some("admin.shopify.com")
            );
        }
    }
}

#[test]
fn items_are_read_by_the_tafs_id_a_page_at_a_time_and_a_404_is_no_items() {
    assert_eq!(taf_items::path("taf 1", None), "/v1/tafs/taf%201/items");
    assert_eq!(
        taf_items::path("taf_2", Some("trip:x")),
        "/v1/tafs/taf_2/items?cursor=trip%3Ax"
    );
    let one = json!({"items": [served()[0].1.clone()], "next": "trip:x"});
    let page = taf_items::answer(200, one.to_string().as_bytes()).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next.as_deref(), Some("trip:x"));
    assert_eq!(taf_items::answer(404, b"{}"), Some(Default::default()));
    assert_eq!(taf_items::answer(503, b"{}"), None);
    assert_eq!(taf_items::answer(200, b"not json"), None);
}

#[test]
fn more_leaves_out_an_item_already_drawn() {
    let all = served();
    let first =
        taf_items::page(&json!({"items": [all[0].1.clone(), all[1].1.clone()], "next": "x"}));
    let mut changed = all[0].1.clone();
    changed["title"]["text"] = json!("changed since");
    let second = taf_items::page(&json!({"items": [changed, all[2].1.clone()]}));
    let drawn = taf_items::after(&first.items, &second);
    let ids: Vec<&str> = drawn.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            first.items[0].id.as_str(),
            first.items[1].id.as_str(),
            second.items[1].id.as_str()
        ]
    );
    assert_eq!(
        drawn[0], first.items[0],
        "the drawn one stays as it was drawn"
    );
    assert_eq!(taf_items::after(&[], &first), first.items);
}

#[test]
fn an_item_missing_what_every_card_needs_is_left_out_never_the_page() {
    let good = served()[0].1.clone();
    let mut no_title = good.clone();
    no_title.as_object_mut().unwrap().remove("title");
    let page = taf_items::page(&json!({"items": [good, no_title, "not an item"]}));
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next, None);
}

/// No source reads an item's kind or look: the card is drawn from what was served, the same for
/// every kind. Only the items' own files are read; a door's or a run's kind elsewhere is another
/// thing. Comments are not a read.
#[test]
fn no_source_reads_an_items_kind_or_look() {
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let mut found = vec![];
    for file in [
        "crates/tafs-core/src/taf_items.rs",
        "crates/tafs-app/src/items_panel.rs",
    ] {
        let source = std::fs::read_to_string(format!("{root}/{file}"))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        for (n, line) in source.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for word in [".kind", ".look"] {
                let reads = code.match_indices(word).any(|(at, _)| {
                    !code[at + word.len()..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                });
                if reads {
                    found.push(format!("{file}:{}", n + 1));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}
